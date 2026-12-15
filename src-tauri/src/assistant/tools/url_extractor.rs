use std::time::Duration;

use rig::tool::Tool;
use serde::Deserialize;
use serde_json::{Value, json};
use url::Url;

use crate::assistant::browser::{Browser, BrowserError};

#[derive(Debug, Deserialize)]
pub(crate) struct UrlExtractorArgs {
    url: String,
}

#[derive(Debug, serde::Serialize)]
pub(crate) struct UrlExtractorOutput {
    url: String,
    title: String,
    markdown: String,
}

#[derive(Debug, thiserror::Error)]
pub(crate) enum UrlExtractorError {
    #[error("url extraction failed: {0}")]
    Extract(String),
    #[error("URL Parser Error: {0}")]
    UrlParserError(#[from] url::ParseError),
    #[error("Browser error: {0}")]
    Browser(#[from] BrowserError),
    #[error("IO Error: {0}")]
    IoError(#[from] std::io::Error),
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct UrlExtractorTool {
    timeout: Duration,
}

impl Default for UrlExtractorTool {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(10),
        }
    }
}

impl Tool for UrlExtractorTool {
    const NAME: &'static str = "url_extractor";

    type Args = UrlExtractorArgs;
    type Output = UrlExtractorOutput;
    type Error = UrlExtractorError;

    fn description(&self) -> String {
        "Visit a web page and return its main content as Markdown, with the \
         page title and final URL. Use it to read an article, documentation \
         page or any URL found by the search tool."
            .into()
    }

    fn parameters(&self) -> Value {
        json!({
            "type": "object",
            "properties": {
                "url": {
                    "type": "string",
                    "description": "Absolute http(s) URL of the page to read.",
                },
            },
            "required": ["url"],
            "additionalProperties": false,
        })
    }

    fn annotations(&self) -> rig::completion::ToolAnnotations {
        rig::completion::ToolAnnotations::default()
            .with_title("URL extractor")
            .with_read_only(true)
            .with_open_world(true)
    }

    async fn call(
        &self,
        context: &mut rig::tool::ToolContext,
        args: Self::Args,
    ) -> Result<Self::Output, Self::Error> {
        log::info!("Url Extractor tool invoked: {args:?}");
        let parsed = Url::parse(args.url.trim())?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return Err(UrlExtractorError::Extract(
                "only http and https urls are allowed".into(),
            ));
        }
        let browser = context.scope::<Browser>().ok_or_else(|| {
            UrlExtractorError::Extract("no shared browser in tool context".into())
        })?;

        let page = browser
            .fetch_page(String::from(parsed), self.timeout)
            .await?;

        let mut document = scraper::Html::parse_document(&page.html);
        super::shared::clean_document(&mut document, None);

        Ok(UrlExtractorOutput {
            url: page.url,
            title: page.title,
            markdown: htmd::convert(document.html())?,
        })
    }
}
