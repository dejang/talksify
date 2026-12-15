mod browser;
mod reporter;
mod stream;
mod tools;

use std::{num::NonZeroUsize, sync::Arc};

use a2ui_core::{
    error::A2uiError,
    prompt::build_prompt_context_v10,
    validation::{parse_client_message_v10, validate_renderer_message_v10},
};
use a2ui_types::v10::catalog::Catalog;
use a2ui_validation::StableSchemaRegistry;
use browser::Browser;
pub use browser::BrowserError;
use rig::{
    Agent,
    completion::{Effort, Reasoning},
    memory::MemoryStore,
    tool::{ToolContext, builtin::ThinkTool},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use stream::TurnReport;
use thiserror::Error;
use tools::shell::ShellTool;

use crate::{
    assistant::{
        reporter::Reporter,
        tools::{
            search::SearchTool, url_extractor::UrlExtractorTool, url_summarizer::UrlSummarizerTool,
        },
    },
    events::{AssistantPayload, OutcomeStatus},
    provider::{ModelProvider, Provider},
};

static UI_DESIGN_RULES: &str = r#"## Visual Design & Interactive Dashboard Standards

You build rich, interactive visual interfaces and dashboards — never flat walls of Text or plain Text-only Cards. Make every response scannable, thorough, and directly explorable.

1. Choose the layout before outputting JSONL:
   - One fact: Column with one sentence and at most one component.
   - One trend, ranking or list: Column with one sentence, one Chart or Table, then the actions.
   - Two or more related measures: a dashboard (rule 2).
   - Two or three views of the same data: Tabs. Three or more separate topics: Sidebar as the root component.
   - When using Sidebar, pass page-level breadcrumbs, title, and subtitle on Sidebar itself; do not wrap Sidebar in a Column with a separate Breadcrumb, title, or subtitle above it.

2. Build a dashboard in a Column with spacing "lg", in this order:
   a. The answer: one xxl Text with the most important number.
   b. The main Chart: full width, the measure that the user asked about.
   c. The details: one or two TwoColumns. Put a Chart on one side and the Table with its exact values on the other.
   d. The controls: filters above the Chart that they change, other Buttons last.
   Do not add metric cards, a Card that only draws a box, the same number twice, or more than three Charts.

3. Choose the Chart by its job:
   - Change over time: line. For one series: area, first in a Card with its details below it.
   - Compare amounts or shares: bar, largest first. Keep the natural order for dates and ages.
   - One number: Text. A ratio for each row: Table with a Progress column.
   - More than five series: Table.
   - One unit per Chart. Two units need two Charts.
   - Put a Text title above each Chart with what it shows and its unit.
   - Give each series the same color in every Chart.

4. Make tables easy to read: align numbers right and put the unit in the column label. Use column children for state (Badge), size (Progress) or yes/no (Checkbox). Use Item for a row that needs its own Button.

5. Pick the richest accurate component for other kinds of information:
   - Long datasets -> Table with Pagination.
   - Compact lists of entities, findings, or links with status/actions -> Item combined with Badge and Avatar.
   - Pictures, diagrams, or visual galleries -> Carousel containing Image (framed with AspectRatio when helpful).
   - Code, shell commands, configs, queries, or logs -> CodeBlock with language, title, and showLineNumbers.
   - Key takeaways, warnings, or verdicts -> Alert.
   - Missing or empty result sets -> Empty.
   - Never fabricate numbers or broken image URLs just to use Chart or Image. When quantitative facts or sources strengthen the answer, gather real data with your tools first.

6. Layer depth with progressive disclosure and drill-down:
   - Keep the main surface crisp and scannable; avoid long prose blocks.
   - Place secondary explanations, sources, and raw details inside Accordion, Collapsible, HoverCard, Popover, Sheet, Drawer, or Dialog.
   - Include interactive drill-down controls (Button, ButtonGroup, DropdownMenu, ToggleGroup, Select, Combobox, DatePicker) wired to clear Actions so the user can filter, compare, switch perspectives, or inspect any item deeper on the same surface. Every interactive control must do something meaningful.

7. Visual hierarchy:
   - Use Breadcrumb (or Sidebar breadcrumbs for Sidebar layouts), Separator, Badge, and Text size/weight/muted color to establish clear hierarchy.
   - Compose rich children inside Dialog, Sheet, Drawer, Tabs, and Sidebar panes rather than plain text alone.

"#;

static DATA_MODEL_RULES: &str = r#"## Data Model Ownership & Consistency

The data model has two writers: you, through updateDataModel, and the user, through interactive components that write to the path their value is bound to. Follow these rules so the UI stays consistent.

1. Renderer-owned input paths. Interactive components (Input, Textarea, Select, RadioGroup, Checkbox, Switch, Slider, ToggleGroup, Combobox, Calendar, DatePicker, Pagination, Sidebar) keep the user's current edit in their value or page binding. Bind every such value to a path under /ui/ (for example /ui/draft-title or /ui/filters-category). Never send an updateDataModel write to a /ui/ path, and never write to a path that an interactive value is bound to, directly or as a parent. Keep your own display and state data outside /ui/.

2. Atomic related updates. A write replaces the whole value at the target path. When values belong together, such as a results list with its totals and loading flag, write them as one object at one path in a single updateDataModel so the UI never shows a half-updated state.

3. Correlate async results. When you push results that depend on a user selection or filter, make each result set identify the selection it answers, and never let an out-of-date result overwrite a newer selection's results. If you cannot guarantee ordering, write each result set under its own key (for example /results/<queryId>) and point the visible list at the key of the currently active selection.

4. Stable record identity. Give every record in a list a stable id field. A row-level action must reference the record by its id, through a path binding to that record's id, never by its position in the array, because order can change between updates. Store per-record state such as selection or edits keyed by id, not by array position.

"#;

static RESPONSE_FORMAT_RULES: &str = r#"## Response Format (JSONL)

Respond ONLY in JSONL: a stream of A2UI 1.0 envelopes, with no free text, no JSON array wrapper, and no markdown code fences. Only use components defined in the catalog.

1. One compact envelope per line, terminated with a newline character (including the last line).
2. Build order: emit a minimal `createSurface` on line 1 first, then `updateComponents` per section, then `updateDataModel` last.
3. Component IDs must be valid UAX #31 identifiers (letters, digits, and underscores only; never use hyphens).
4. Flat component list: define every component at top level in `components` with its own `id`. Every `ChildList` property (`children`, `columns[*].children`, `media`, `actions`, `trigger`, `content`, `panes`, `start`, `end`, `header`, `footer`, `Carousel.items`) takes only string component IDs (`["id_1","id_2"]`) or a template object, never inline component objects (`[{"component":...}]`).
5. Repeated content (lists, rows, cards): set `"children"` to a single template object `{"componentId":"<template_id>","path":"/array"}`; never wrap the template object in an array `[...]`. Bindings inside the template use `"@path"`; a bare `"path"` key does not resolve.
6. `catalogId` is a schema identifier URI only; never fetch it with `url_summarizer` or `search`.

"#;

#[derive(Error, Debug)]
pub enum AssistantError {
    #[error("Provider error: {0}")]
    Provider(String),
    #[error("Browser error: {0}")]
    Browser(#[from] BrowserError),
    #[error("A2UI error: {0}")]
    A2ui(#[from] A2uiError),
    #[error("SerDe error: {0}")]
    SerDe(#[from] serde_json::Error),
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ThinkingLevel {
    #[serde(rename = "default")]
    ServerDefault,
    Off,
    #[serde(untagged)]
    Effort(Effort),
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default)]
pub struct AssistantOptions {
    pub thinking_level: ThinkingLevel,
    pub parallelism: NonZeroUsize,
    pub max_repair_attempts: u32,
}

impl Default for AssistantOptions {
    fn default() -> Self {
        Self {
            thinking_level: ThinkingLevel::Effort(Effort::Low),
            parallelism: const {
                match NonZeroUsize::new(3) {
                    Some(limit) => limit,
                    None => panic!("The default page read limit must be positive"),
                }
            },
            max_repair_attempts: 2,
        }
    }
}

pub struct Assistant<P = Provider> {
    agent: Option<Agent>,
    provider: P,
    browser: Arc<Browser>,
    memory: MemoryStore,
    catalog_schema: Value,
    options: AssistantOptions,
    emit: Arc<dyn Fn(AssistantPayload) + Send + Sync>,
}

impl<P: ModelProvider> Assistant<P> {
    pub fn new(
        provider: P,
        options: AssistantOptions,
        on_event: Arc<dyn Fn(AssistantPayload) + Send + Sync>,
    ) -> Result<Self, AssistantError> {
        let catalog_schema: Value = serde_json::from_str(include_str!("a2ui_catalog.json"))?;

        StableSchemaRegistry::new()
            .with_catalog(catalog_schema.clone())
            .map_err(A2uiError::Validation)?;
        let browser = Arc::new(Browser::new(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:162.0) Gecko/20100101 Firefox/162.0",
        )?);
        Ok(Self {
            agent: None,
            provider,
            browser,
            memory: MemoryStore::default(),
            catalog_schema,
            options,
            emit: on_event,
        })
    }

    pub fn reconfigure(&mut self, options: AssistantOptions, update: impl FnOnce(&P) -> P) {
        self.provider = update(&self.provider);
        self.options = options;
        self.agent = None;
    }

    fn build_agent(&self) -> Result<Agent, AssistantError> {
        let builder = self.provider.agent().map_err(AssistantError::Provider)?;
        let catalog_schema = &self.catalog_schema;
        let catalog = Catalog::from_json(catalog_schema.clone())?;
        let prompt_context = build_prompt_context_v10(&catalog, catalog_schema);
        let catalog_schema_json =
            serde_json::to_string(catalog_schema).map_err(A2uiError::Serialization)?;
        let common_types: Value = serde_json::from_str(include_str!("a2ui_common_types.json"))?;
        let common_types_json =
            serde_json::to_string(&common_types).map_err(A2uiError::Serialization)?;
        let catalog_id = catalog.catalog_id.as_str();
        let preamble = format!(
            "{response_format_rules}## Streaming JSONL Examples\n\n\
             {{\"version\":\"1.0\",\"createSurface\":{{\"surfaceId\":\"main\",\"catalogId\":\"{catalog_id}\"}}}}\n\
             {{\"version\":\"1.0\",\"updateComponents\":{{\"surfaceId\":\"main\",\"components\":[{{\"id\":\"root\",\"component\":\"Column\",\"spacing\":\"lg\",\"children\":[\"headline\",\"list\"]}},{{\"id\":\"headline\",\"component\":\"Text\",\"text\":\"Top result\",\"size\":\"xxl\",\"weight\":\"bold\"}}]}}}}\n\
             {{\"version\":\"1.0\",\"updateComponents\":{{\"surfaceId\":\"main\",\"components\":[{{\"id\":\"list\",\"component\":\"Column\",\"spacing\":\"sm\",\"children\":{{\"componentId\":\"row_tpl\",\"path\":\"/items\"}}}},{{\"id\":\"row_tpl\",\"component\":\"Text\",\"text\":{{\"@path\":\"name\"}}}}]}}}}\n\
             {{\"version\":\"1.0\",\"updateDataModel\":{{\"surfaceId\":\"main\",\"path\":\"/items\",\"value\":[{{\"id\":\"a\",\"name\":\"Alpha\"}},{{\"id\":\"b\",\"name\":\"Beta\"}}]}}}}\n\n\
             Delete a surface:\n\
             {{\"version\":\"1.0\",\"deleteSurface\":{{\"surfaceId\":\"main\"}}}}\n\n\
             {ui_design_rules}\
             {data_model_rules}\
             ## Handling User Interactions\n\n\
             When the user interacts with a component (such as clicking a Button), you receive an A2UI 1.0 renderer-to-agent JSON message containing an `action` object with `name`, `surfaceId`, `sourceComponentId`, `timestamp`, `context`, and optional `userMessage`. Respond with valid A2UI 1.0 JSON messages to update the UI. For an existing `surfaceId`, use `updateComponents`, `updateDataModel`, or `deleteSurface`; do not send `createSurface` for a `surfaceId` that already exists unless you first send `deleteSurface` for it.\n\n\
             {protocol_description}\n\n\
             ## Catalog Schema\n\n\
             ```json\n{catalog_schema_json}\n```\n\n\
             ## Common Types (resolves the catalog schema's $refs)\n\n\
             The catalog schema references types in `common_types.json` (e.g. `Action`, `DynamicString`, `DynamicBoolean`). Follow these definitions precisely.\n\n\
             ```json\n{common_types_json}\n```\n",
            response_format_rules = RESPONSE_FORMAT_RULES,
            ui_design_rules = UI_DESIGN_RULES,
            data_model_rules = DATA_MODEL_RULES,
            protocol_description = prompt_context.protocol_description,
        );
        let builder = match self.options.thinking_level {
            ThinkingLevel::ServerDefault => builder,
            ThinkingLevel::Off => builder.reasoning(Reasoning::Off),
            ThinkingLevel::Effort(effort) => builder.reasoning(effort),
        };
        let agent = builder
            .memory(self.memory.clone())
            .conversation("assistant")
            .preamble(preamble)
            .tool(ShellTool::default())
            .tool(SearchTool::default())
            .tool(UrlExtractorTool::default())
            .tool(UrlSummarizerTool::new(
                self.provider.agent().map_err(AssistantError::Provider)?,
                self.options.parallelism,
                100,
                Reporter::new(self.emit.clone()),
            ))
            .tool(ThinkTool)
            .parallel_tool_calls(true)
            .default_max_turns(100)
            .build();

        Ok(agent)
    }

    pub fn reset_conversation(&mut self) {
        self.agent = None;
        self.memory = MemoryStore::default();
        self.provider.reset_conversation();
        if let Err(err) = self.browser.close() {
            log::error!("Error closing browser: {err}");
        }
    }

    pub async fn prompt(&mut self, text: &str) -> Result<(), AssistantError> {
        if self.agent.is_none() {
            match self.build_agent() {
                Ok(agent) => self.agent = Some(agent),
                Err(AssistantError::Provider(message)) => {
                    log::error!("Assistant provider setup failed: {message}");
                    (self.emit)(AssistantPayload::Outcome {
                        status: OutcomeStatus::Failed,
                        accepted: 0,
                        rejected: 0,
                        failures: vec![message],
                    });
                    return Ok(());
                }
                Err(error) => return Err(error),
            }
        }
        let mut turn = self.run_turn(text).await;

        for attempt in 0..self.options.max_repair_attempts {
            let Some(prompt) = turn.repair_prompt() else {
                break;
            };
            log::warn!("repair attempt {attempt}");
            let repair = self.run_turn(&prompt).await;
            turn.merge_repair(repair);
        }

        (self.emit)(turn.into_payload());
        Ok(())
    }

    async fn run_turn(&self, prompt: &str) -> TurnReport {
        let Some(agent) = self.agent.as_ref() else {
            return TurnReport::default();
        };
        let ctx = ToolContext::default().with_scope(self.browser.clone());
        let stream =
            Reporter::new(self.emit.clone()).stream(agent.prompt(prompt).tool_context(ctx));
        TurnReport::consume(stream, &self.catalog_schema, &self.emit).await
    }
}

pub fn parse_action_input(raw_message: &str) -> Result<Option<String>, AssistantError> {
    let msg = parse_client_message_v10(raw_message.as_bytes())?;
    let Some(action) = &msg.action else {
        if let Some(error) = &msg.error {
            log::warn!("renderer reported A2UI error: {error:?}");
        }
        return Ok(None);
    };
    validate_renderer_message_v10(&msg, action.surface_id.as_str())?;
    Ok(Some(serde_json::to_string(&msg)?))
}
