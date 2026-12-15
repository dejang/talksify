pub(super) fn clean_document(
    document: &mut scraper::Html,
    class_matcher: Option<&dyn Fn(&str) -> bool>,
) {
    let noise = [
        "img", "script", "style", "noscript", "iframe", "svg", "nav", "footer", "form", "button",
        "select", "textarea", "aside",
    ];

    let mut remove = Vec::new();

    for node in document.tree.nodes() {
        let scraper::Node::Element(element) = node.value() else {
            continue;
        };
        let tag = element.name.local.as_ref();
        if noise.contains(&tag)
            || (class_matcher.is_some_and(|m| element.attr("class").is_some_and(m)))
        {
            remove.push(node.id());
            continue;
        }
        if tag != "a" {
            continue;
        }
        let has_text = scraper::ElementRef::wrap(node)
            .is_some_and(|element| element.text().any(|part| !part.trim().is_empty()));
        if !has_text {
            remove.push(node.id());
        }
    }

    for id in remove {
        if let Some(mut node) = document.tree.get_mut(id) {
            node.detach();
        }
    }
}
