use std::num::NonZeroUsize;

use futures::{StreamExt, TryStreamExt, stream};
use rig::{
    Agent, AgentBuilder, ErrorKind,
    completion::PromptError,
    tool::{Tool, ToolContext, ToolExecutionError},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::assistant::reporter::Reporter;

use super::url_extractor::UrlExtractorTool;

#[derive(Debug, Deserialize)]
pub(crate) struct UrlSummarizerArgs {
    urls: Vec<String>,
    scope: String,
}

#[derive(Debug, Serialize)]
#[serde(untagged)]
pub(crate) enum UrlSummary {
    Ok { url: String, summary: String },
    Err { url: String, error: String },
}

pub(crate) struct UrlSummarizerTool {
    agent: Agent,
    max_concurrency: NonZeroUsize,
}

impl UrlSummarizerTool {
    pub(crate) fn new(
        builder: AgentBuilder,
        max_concurrency: NonZeroUsize,
        max_turns: usize,
        reporter: Reporter,
    ) -> Self {
        let agent = builder
            .name("url_summarizer")
            .preamble(
                "You are a web research reader. Use the url_extractor tool to read the given \
                 URL, then return a concise, factual summary focused strictly on the requested \
                 research scope. Include concrete facts and omit unrelated page content.",
            )
            .add_hook(reporter)
            .tool(UrlExtractorTool::default())
            .default_max_turns(max_turns)
            .build();

        Self {
            agent,
            max_concurrency,
        }
    }

    async fn summarize(
        &self,
        context: ToolContext,
        scope: &str,
        url: String,
    ) -> Result<UrlSummary, ToolExecutionError> {
        let prompt = format!(
            "Research scope:\n{scope}\n\n\
             Read this URL with url_extractor and summarize what is relevant to the scope:\n{url}",
        );
        match self.agent.prompt(prompt).tool_context(context).await {
            Ok(response) => Ok(UrlSummary::Ok {
                url,
                summary: response.output(),
            }),
            Err(PromptError::Report(report)) if report.kind == ErrorKind::Provider => {
                Err(report.into())
            }
            Err(error) => Ok(UrlSummary::Err {
                url,
                error: error.to_string(),
            }),
        }
    }
}

impl Tool for UrlSummarizerTool {
    const NAME: &'static str = "url_summarizer";

    type Args = UrlSummarizerArgs;
    type Output = Vec<UrlSummary>;
    type Error = ToolExecutionError;

    fn description(&self) -> String {
        "Read a list of URLs in parallel using reader subagents and return a concise summary \
         for each page focused on the given research scope. Use this after the search tool \
         to inspect the most relevant hits."
            .into()
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "urls": {
                    "type": "array",
                    "items": { "type": "string" },
                    "description": "Absolute http(s) URLs to read and summarize.",
                },
                "scope": {
                    "type": "string",
                    "description": "What information to extract from each page.",
                },
            },
            "required": ["urls", "scope"],
            "additionalProperties": false,
        })
    }

    fn annotations(&self) -> rig::completion::ToolAnnotations {
        rig::completion::ToolAnnotations::default()
            .with_title("URL summarizer")
            .with_read_only(true)
            .with_open_world(true)
    }

    async fn call(
        &self,
        context: &mut ToolContext,
        args: Self::Args,
    ) -> Result<Self::Output, Self::Error> {
        stream::iter(args.urls)
            .map(|url| self.summarize(context.for_dispatch(), &args.scope, url))
            .buffer_unordered(self.max_concurrency.get())
            .try_collect()
            .await
    }
}
