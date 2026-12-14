//! Passive HTML extraction: no scripts, subresource loads, or document base overrides.

use std::collections::HashSet;

use scraper::{ElementRef, Html, Node, Selector};

pub(super) struct Page {
    pub(super) title: String,
    pub(super) text: String,
    pub(super) links: Vec<(String, String)>,
}

const MAX_LINKS: usize = 20;
const MAX_LINK_LABEL_CHARS: usize = 120;
const MAX_LINK_URL_CHARS: usize = 2_000;

pub(super) fn extract_html(raw: &str, base: &reqwest::Url) -> Page {
    let document = Html::parse_document(raw);
    let title = document
        .select(&selector("head title"))
        .next()
        .map(|element| normalize_spaces(&element.text().collect::<String>()))
        .unwrap_or_default();

    // An empty or hidden article must not hide useful content elsewhere in the body.
    // In particular, a JavaScript-only application shell is legitimately empty.
    let mut selected = None;
    for candidate_selector in ["article", "main", "[role=main]"] {
        for element in document.select(&selector(candidate_selector)) {
            if is_visible(element) {
                let text = extract_text(element);
                if !text.is_empty() {
                    selected = Some((element, text));
                    break;
                }
            }
        }
        if selected.is_some() {
            break;
        }
    }
    let (root, text) = selected.unwrap_or_else(|| {
        let root = document
            .select(&selector("body"))
            .next()
            .unwrap_or_else(|| document.root_element());
        (root, extract_text(root))
    });

    let mut links = Vec::new();
    let mut seen = HashSet::new();
    for anchor in root.select(&selector("a[href]")) {
        if !is_visible(anchor) {
            continue;
        }
        let Some(href) = anchor.value().attr("href") else {
            continue;
        };
        // Always resolve against the actual response URL, never HTML's <base>.
        let Ok(mut url) = base.join(href.trim()) else {
            continue;
        };
        if !matches!(url.scheme(), "http" | "https")
            || url.host_str().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            continue;
        }
        // Fragments do not identify different HTTP resources for this reader.
        url.set_fragment(None);
        let url = url.to_string();
        if url.chars().count() > MAX_LINK_URL_CHARS || !seen.insert(url.clone()) {
            continue;
        }
        let label = normalize_spaces(&extract_text(anchor))
            .chars()
            .take(MAX_LINK_LABEL_CHARS)
            .collect();
        links.push((label, url));
        if links.len() == MAX_LINKS {
            break;
        }
    }

    Page { title, text, links }
}

fn selector(value: &str) -> Selector {
    Selector::parse(value).expect("static HTML selector")
}

fn normalize_spaces(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn excluded(element: ElementRef<'_>) -> bool {
    matches!(
        element.value().name(),
        "script"
            | "style"
            | "head"
            | "nav"
            | "footer"
            | "header"
            | "aside"
            | "template"
            | "noscript"
            | "svg"
            | "iframe"
    ) || element.value().attr("hidden").is_some()
        || element
            .value()
            .attr("aria-hidden")
            .is_some_and(|value| value.trim().eq_ignore_ascii_case("true"))
        || element.value().attr("style").is_some_and(|style| {
            // Only common inline declarations; external CSS is not evaluated.
            style.split(';').any(|declaration| {
                let Some((property, value)) = declaration.split_once(':') else {
                    return false;
                };
                let property = property.trim().to_ascii_lowercase();
                let value = value
                    .split('!')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase();
                matches!(
                    (property.as_str(), value.as_str()),
                    ("display", "none")
                        | ("visibility", "hidden" | "collapse")
                        | ("opacity", "0" | "0.0")
                )
            })
        })
}

fn is_visible(element: ElementRef<'_>) -> bool {
    !excluded(element)
        && !element
            .ancestors()
            .filter_map(ElementRef::wrap)
            .any(excluded)
}

fn block_element(name: &str) -> bool {
    matches!(
        name,
        "address"
            | "article"
            | "blockquote"
            | "dd"
            | "div"
            | "dl"
            | "dt"
            | "fieldset"
            | "figcaption"
            | "figure"
            | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "hr"
            | "li"
            | "main"
            | "ol"
            | "p"
            | "pre"
            | "section"
            | "table"
            | "tr"
            | "ul"
    )
}

fn newline(text: &mut String) {
    while text.ends_with(' ') {
        text.pop();
    }
    if !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
}

fn append_text(text: &mut String, fragment: &str) {
    for character in fragment.chars() {
        if character.is_whitespace() {
            if !text.is_empty() && !text.ends_with([' ', '\n']) {
                text.push(' ');
            }
        } else {
            text.push(character);
        }
    }
}

fn extract_text(element: ElementRef<'_>) -> String {
    if !is_visible(element) {
        return String::new();
    }
    let mut text = String::new();
    // Explicit enter/exit frames avoid consuming the call stack on deeply nested,
    // untrusted HTML. Excluded subtrees are never pushed onto the work stack.
    let mut stack = vec![(*element, false)];
    while let Some((node, exiting)) = stack.pop() {
        match node.value() {
            Node::Text(fragment) => append_text(&mut text, &fragment.text),
            Node::Element(_) => {
                let Some(current) = ElementRef::wrap(node) else {
                    continue;
                };
                if excluded(current) {
                    continue;
                }
                let name = current.value().name();
                if block_element(name) || name == "br" {
                    newline(&mut text);
                }
                // Table cells should not run adjacent words together.
                if matches!(name, "td" | "th") {
                    append_text(&mut text, " ");
                }
                if !exiting && name != "br" {
                    stack.push((node, true));
                    stack.extend(current.children().rev().map(|child| (child, false)));
                }
            }
            _ => {}
        }
    }
    text.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(html: &str) -> Page {
        extract_html(
            html,
            &reqwest::Url::parse("https://example.com/docs/page.html").unwrap(),
        )
    }

    #[test]
    fn malformed_html_is_repaired_and_entities_are_decoded() {
        let result =
            page("<title> A &amp; B </title><p>Hello <b>world</b>! &copy; &#x4e2d;<p>Next");
        assert_eq!(result.title, "A & B");
        assert_eq!(result.text, "Hello world! © 中\nNext");
    }

    #[test]
    fn inline_text_and_paragraph_heading_list_boundaries_are_preserved() {
        let result = page("<h1>Heading</h1><p>A <em>small</em> sentence.</p><ul><li>One<li>Two</ul><p>Last<br>line</p>");
        assert_eq!(
            result.text,
            "Heading\nA small sentence.\nOne\nTwo\nLast\nline"
        );
    }

    #[test]
    fn article_wins_over_main_and_surrounding_body() {
        let result = page("<p>Outside</p><main>Main <article><p>Article</p><a href='/inside'>Read</a></article></main><a href='/outside'>Other</a>");
        assert_eq!(result.text, "Article\nRead");
        assert_eq!(
            result.links,
            vec![("Read".into(), "https://example.com/inside".into())]
        );
    }

    #[test]
    fn main_and_role_main_are_used_when_articles_are_empty() {
        assert_eq!(
            page(
                "<article><script>x</script></article><main><p>Main text</p></main><p>Outside</p>"
            )
            .text,
            "Main text"
        );
        assert_eq!(
            page(
                "<article hidden>Hidden</article><div role='main'>Role content</div><p>Outside</p>"
            )
            .text,
            "Role content"
        );
    }

    #[test]
    fn empty_candidates_fall_back_to_body() {
        let result = page(
            "<article> \n </article><main><span hidden>Gone</span></main><p>Fallback body</p>",
        );
        assert_eq!(result.text, "Fallback body");
    }

    #[test]
    fn excluded_elements_and_hidden_ancestors_are_removed() {
        let result = page("<head><title>Title</title><style>CSS</style></head><nav><article>Bad candidate</article><a href='/nav'>Nav</a></nav><header>Header</header><aside>Aside</aside><footer>Footer</footer><template>Template</template><noscript>No JS</noscript><svg><text>SVG</text></svg><iframe>Frame</iframe><div hidden><p>Hidden child</p><a href='/hidden'>Hidden link</a></div><div aria-hidden=' TRUE '><main>Bad main</main></div><script>JS</script><p>Visible <span hidden>secret</span>text</p><span aria-hidden='false'>Still visible</span>");
        assert_eq!(result.title, "Title");
        assert_eq!(result.text, "Visible text\nStill visible");
        assert!(result.links.is_empty());
    }

    #[test]
    fn relative_links_use_response_url_not_base_tag_and_are_deduplicated() {
        let result = page("<base href='https://wrong.test/'><p><a href='../guide?q=1&amp;x=2#first'> A &amp; B </a><a href='https://example.com/guide?q=1&amp;x=2#second'>Duplicate</a><a href='//other.test/path'>Other</a></p>");
        assert_eq!(
            result.links,
            vec![
                ("A & B".into(), "https://example.com/guide?q=1&x=2".into()),
                ("Other".into(), "https://other.test/path".into()),
            ]
        );
    }

    #[test]
    fn dangerous_schemes_and_credentials_are_rejected() {
        let result = page("<a href='javascript:alert(1)'>JS</a><a href='data:text/plain,hi'>Data</a><a href='file:///etc/passwd'>File</a><a href='mailto:a@example.com'>Mail</a><a href='https://user:password@example.com/x'>Credentials</a><a href='https://user@example.com/x'>User</a><a href='http://example.com/good'>Good</a>");
        assert_eq!(
            result.links,
            vec![("Good".into(), "http://example.com/good".into())]
        );
    }

    #[test]
    fn links_are_bounded_without_truncating_body() {
        let long_label = "文".repeat(140);
        let mut html = format!(
            "<a href='/long'>{long_label}</a><a href='/{}'>Too long URL</a>",
            "x".repeat(2_001)
        );
        for index in 0..30 {
            html.push_str(&format!("<a href='/item/{index}'>Item {index}</a> "));
        }
        let result = page(&html);
        assert_eq!(result.links.len(), MAX_LINKS);
        assert_eq!(result.links[0].0.chars().count(), MAX_LINK_LABEL_CHARS);
        assert!(result
            .links
            .iter()
            .all(|(_, url)| url.chars().count() <= MAX_LINK_URL_CHARS));
        assert!(result.text.contains(&long_label));
        assert!(result.text.contains("Item 29"));
    }

    #[test]
    fn dynamic_application_shell_has_no_invented_body() {
        let result = page("<!doctype html><html><head><title>App</title></head><body><div id='root'></div><script src='/app.js'></script></body></html>");
        assert_eq!(result.title, "App");
        assert!(result.text.is_empty());
        assert!(result.links.is_empty());
        assert!(page("").text.is_empty());
    }

    #[test]
    fn common_inline_hidden_styles_are_excluded_with_their_links() {
        let result = page("<div style='DISPLAY: none !important'><a href='/hidden'>Secret</a></div><p style='visibility:hidden'>Hidden</p><span style='opacity:0'>Invisible</span><p style='display:block'>Visible</p>");
        assert_eq!(result.text, "Visible");
        assert!(result.links.is_empty());
    }

    #[test]
    fn deeply_nested_html_uses_iterative_text_extraction() {
        let depth = 8_192;
        let html = format!(
            "<main>{}<p>Deep <b>content</b></p>{}<p>After</p></main>",
            "<div>".repeat(depth),
            "</div>".repeat(depth),
        );
        assert_eq!(page(&html).text, "Deep content\nAfter");
    }
}
