use std::time::Duration;

use rig::tool::Tool;
use serde::Deserialize;
use serde_json::{Value, json};
use url::Url;

use crate::assistant::browser::{Browser, BrowserError};

#[derive(Debug, Deserialize)]
pub(crate) struct SearchArgs {
    query: String,
}

#[derive(Debug, serde::Serialize)]
pub(crate) struct SearchOutput {
    markdown: String,
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum SearchError {
    #[error("web search failed: {0}")]
    Search(String),
    #[error("URL Parser Error: {0}")]
    UrlParserError(#[from] url::ParseError),
    #[error("Browser error: {0}")]
    Browser(#[from] BrowserError),
    #[error("IO Error: {0}")]
    IoError(#[from] std::io::Error),
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct SearchTool {
    timeout: Duration,
}

impl Default for SearchTool {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(10),
        }
    }
}

impl Tool for SearchTool {
    const NAME: &'static str = "search";

    type Args = SearchArgs;
    type Output = SearchOutput;
    type Error = SearchError;

    fn description(&self) -> String {
        "Search the web and return the results page as Markdown: each hit's \
         title, link and snippet. Use it to look up facts, documentation or \
         current events on the internet."
            .into()
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "query": {
                    "type": "string",
                    "description": "Search query.",
                },
            },
            "required": ["query"],
            "additionalProperties": false,
        })
    }

    fn annotations(&self) -> rig::completion::ToolAnnotations {
        rig::completion::ToolAnnotations::default()
            .with_title("Web search")
            .with_read_only(true)
            .with_open_world(true)
    }

    async fn call(
        &self,
        context: &mut rig::tool::ToolContext,
        args: Self::Args,
    ) -> Result<Self::Output, Self::Error> {
        log::info!("Search tool invoked: {args:?}");
        let query = args.query.trim().to_owned();
        if query.is_empty() {
            return Err(SearchError::Search("empty query".into()));
        }
        let browser = context
            .scope::<Browser>()
            .ok_or_else(|| SearchError::Search("no shared browser in tool context".into()))?;

        let output = self.search(&query, &browser).await?;
        log::debug!("search results: {output:?}");
        Ok(output)
    }
}

impl SearchTool {
    async fn search(&self, query: &str, browser: &Browser) -> Result<SearchOutput, SearchError> {
        let mut url = Url::parse("https://html.duckduckgo.com/html/")?;
        url.query_pairs_mut().append_pair("q", query);

        let page = browser.fetch_page(url.as_str(), self.timeout).await?;

        let mut document = scraper::Html::parse_document(&page.html);
        super::shared::clean_document(
            &mut document,
            Some(&|class: &str| class.contains("result--ad")),
        );

        // clean links
        let mut remove = Vec::new();
        let mut relink = Vec::new();

        for node in document.tree.nodes() {
            let scraper::Node::Element(element) = node.value() else {
                continue;
            };
            if element.name.local.as_ref() != "a" {
                continue;
            }
            let Some(href) = element.attr("href") else {
                continue;
            };
            let target = href
                .split_once("uddg=")
                .and_then(|(_, query)| query.split('&').next())
                .and_then(|encoded| {
                    percent_encoding::percent_decode_str(encoded)
                        .decode_utf8()
                        .ok()
                })
                .map(std::borrow::Cow::into_owned);
            match target {
                Some(target) => relink.push((node.id(), target)),
                None => remove.push(node.id()),
            }
        }

        for id in remove {
            if let Some(mut node) = document.tree.get_mut(id) {
                node.detach();
            }
        }
        for (id, target) in relink {
            if let Some(mut node) = document.tree.get_mut(id)
                && let scraper::Node::Element(element) = node.value()
            {
                for (name, value) in &mut element.attrs {
                    if name.local.as_ref() == "href" {
                        *value = target.clone().into();
                    }
                }
            }
        }

        Ok(SearchOutput {
            markdown: htmd::convert(document.html())?,
        })
    }
}
