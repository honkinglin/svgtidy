//! Things that must stay because removing or changing them would alter the rendering. Each of
//! these was a bug once.

use svgtidy::optimize;

/// Optimizes the content of an `<svg>` and returns the new content.
fn optimize_content(content: &str) -> String {
    let output = optimize(&format!("<svg>{content}</svg>"));
    let content = output.strip_prefix("<svg>").expect("starts with <svg>");
    content
        .strip_suffix("</svg>")
        .expect("ends with </svg>")
        .to_string()
}

#[track_caller]
fn assert_unchanged(content: &str) {
    assert_eq!(optimize_content(content), content);
}

#[test]
fn keeps_the_size_of_the_image() {
    let svg = r#"<svg height="48" viewBox="0 -960 960 960" width="48"><path d="M0 0h9v9z"/></svg>"#;
    assert_eq!(optimize(svg), svg);
}

#[test]
fn keeps_paint_attributes_that_override_inherited_ones() {
    assert_unchanged(
        r#"<g stroke="red"><path d="M0 0h9v9z"/><path d="M1 0h9v9z" stroke="none"/></g>"#,
    );
    assert_unchanged(
        r#"<g stroke="red" stroke-width="3"><path d="M0 0h9v9z"/><path d="M1 0h9v9z" stroke-width="1"/></g>"#,
    );
    // <use> passes its own attributes on.
    assert_unchanged(
        r##"<defs><path d="M0 0h9v9z" fill="#000" id="a"/></defs><use fill="red" href="#a"/>"##,
    );
}

#[test]
fn removes_paint_attributes_that_change_nothing() {
    assert_eq!(
        optimize_content(r#"<path d="M0 0h9v9z" stroke="none" stroke-width="2"/>"#),
        r#"<path d="M0 0h9v9z"/>"#
    );
}

#[test]
fn keeps_inheritable_rules_on_groups() {
    assert_unchanged(
        r#"<g fill-rule="evenodd"><path d="M0 0h9v9z"/><path d="M1 0h9v9z" fill="red"/></g>"#,
    );
}

#[test]
fn keeps_spaces_between_tspans() {
    assert_unchanged("<text><tspan>a</tspan> <tspan>b</tspan></text>");
}

#[test]
fn keeps_empty_elements_that_are_referenced() {
    // An empty mask hides everything.
    assert_unchanged(r##"<mask id="a"/><path d="M0 0h9v9z" mask="url(#a)"/>"##);
}

#[test]
fn keeps_shapes_that_a_stylesheet_selects_by_name() {
    let output = optimize_content(
        r#"<style>rect,g>line{fill:red}</style><rect width="9" height="9"/><line x2="9"/>"#,
    );
    assert!(output.contains("<rect"), "{output}");
}

#[test]
fn keeps_group_transforms_with_an_origin() {
    assert_unchanged(
        r#"<g transform="rotate(45)" transform-origin="center"><path d="M0 0h9v9z"/></g>"#,
    );
}

#[test]
fn keeps_enough_decimals_in_matrices() {
    // With .963 instead of .9634 a point at x = 1000 would be off by 0.4.
    assert_unchanged(r#"<path d="M0 0h9v9z" transform="matrix(.9634 0 0 .9634 -958 -643)"/>"#);
}

#[test]
fn keeps_transform_lists_without_separators() {
    assert_eq!(
        optimize_content(r#"<path d="M0 0h9v9z" transform="translate(10-5)"/>"#),
        r#"<path d="M0 0h9v9z" transform="translate(10-5)"/>"#
    );
}

#[test]
fn keeps_almost_closed_arcs() {
    // Rounding the end point to 0 would make the circle disappear.
    let output = optimize_content(r#"<path d="M35.7778 43.6811a4.1686 4.1686 0 1 0 .0004 0z"/>"#);
    assert!(output.contains(".0004 0z"), "{output}");
}

#[test]
fn does_not_mix_up_ids_with_a_common_prefix() {
    let output = optimize_content(
        r##"<linearGradient id="grad"><stop stop-color="red"/><stop offset="1"/></linearGradient><linearGradient id="grad1"><stop stop-color="blue"/><stop offset="1"/></linearGradient><path d="M0 0h9v9z" fill="url(#grad)"/><path d="M1 0h9v9z" fill="url(#grad1)"/>"##,
    );
    assert!(
        output.contains("url(#a)") && output.contains("url(#b)"),
        "{output}"
    );
}

#[test]
fn keeps_ids_that_start_with_a_digit() {
    let output = optimize_content(r##"<defs><path d="M0 0h9v9z" id="1"/></defs><use href="#1"/>"##);
    assert!(
        output.contains(r#"id="1""#) && output.contains(r##"href="#1""##),
        "{output}"
    );
}

#[test]
fn keeps_ids_that_animations_wait_for() {
    let output = optimize_content(
        r#"<circle r="5"><animate attributeName="r" dur="1s" id="first" to="9"/><animate attributeName="r" begin="first.end+1s" dur="1s" to="5"/></circle>"#,
    );
    assert!(
        output.contains(r#"id="a""#) && output.contains(r#"begin="a.end+1s""#),
        "{output}"
    );
}

#[test]
fn keeps_hidden_elements_that_an_animation_shows() {
    assert_unchanged(
        r#"<path d="M0 0h9v9z" display="none"><set attributeName="display" begin="1s" to="inline"/></path>"#,
    );
}

#[test]
fn keeps_compact_paths() {
    let d = "M22.2027 1.7925H4.2812c-1.3897 0-2.2795 1.4698-1.6293 2.6917z";
    let output = optimize_content(&format!(r#"<path d="{d}"/>"#));
    assert_eq!(
        output,
        r#"<path d="M22.203 1.793H4.281c-1.389 0-2.279 1.469-1.629 2.691z"/>"#
    );
    // Numbers with a decimal point need no space before the next point.
    assert_unchanged(r#"<path d="M1.5.5z"/>"#);
}

#[test]
fn keeps_entities_in_css() {
    // The `;` of `&quot;` does not end a declaration.
    assert_unchanged(r#"<text style="font-family:&quot;A B&quot;;fill:red">a</text>"#);
    assert_unchanged(
        r#"<style>.a{font-family:&quot;A B&quot;;fill:red}</style><path class="a" d="M0 0h9v9z"/>"#,
    );
}

#[test]
fn escapes_css_from_cdata() {
    assert_eq!(
        optimize_content(
            "<style><![CDATA[.a{fill:url(x?a&b)}]]></style><style>.b{fill:red}</style>"
        ),
        "<style>.a{fill:url(x?a&amp;b)}\n.b{fill:red}</style>"
    );
}

#[test]
fn keeps_stylesheets_with_imports_apart() {
    assert_unchanged("<style>.a{fill:red}.a{x:1}</style><style>@import url(b.css);</style>");
}

#[test]
fn inlined_styles_keep_the_cascade() {
    // `.b` comes later and wins; as a style attribute `.a` would.
    assert_unchanged(
        r#"<style>.a{fill:red}.b{fill:#00f}</style><path class="a b" d="M0 0h9v9z"/><path class="b" d="M9 0h9v9z"/>"#,
    );
    // An id wins over a class that comes later.
    assert_eq!(
        optimize_content(
            r#"<style>#x{fill:red}.b{fill:#00f}</style><path class="b" d="M0 0h9v9z" id="x"/>"#
        ),
        r#"<path d="M0 0h9v9z" style="fill:red"/>"#
    );
    // The second stylesheet is not understood, and could override the first.
    assert_unchanged(
        r#"<style>.a{fill:red}</style><style media="all">.a{fill:#00f}</style><path class="a" d="M0 0h9v9z"/>"#,
    );
}

#[test]
fn does_not_repeat_styles_to_inline_them() {
    assert_unchanged(
        r#"<style>.a,.b{fill:url(#x)}</style><path class="a" d="M0 0h9v9z"/><path class="b" d="M9 0h9v9z"/><path class="b" d="M9 9h9v9z"/>"#,
    );
}
