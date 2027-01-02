//! Things that must stay because removing or changing them would alter the rendering. Each of
//! these was a bug once.

use svgtidy::pipeline::OptimizeOptions;
use svgtidy::{optimize, optimize_with_options};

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
    assert_unchanged(r#"<text transform="matrix(.9634 0 0 .9634 -958 -643)">a</text>"#);
}

#[test]
fn keeps_transform_lists_without_separators() {
    assert_eq!(
        optimize_content(r#"<text transform="translate(10-5)">a</text>"#),
        r#"<text transform="translate(10-5)">a</text>"#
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
fn keeps_css_in_cdata_if_escapes_are_longer() {
    let css = ".a{fill:url(x?a&b&c&d&e&f&g&h)}";
    assert_eq!(
        optimize_content(&format!(
            "<style><![CDATA[{css}]]></style><style><![CDATA[{css}]]></style>"
        )),
        format!("<style><![CDATA[{css}\n{css}]]></style>")
    );
    assert_unchanged(&format!(
        "<style><![CDATA[{css}]]></style><style>.b{{fill:red}}</style>"
    ));
}

#[test]
fn keeps_attributes_that_a_stylesheet_selects() {
    assert_unchanged("<style>@media screen{[fill='#ff0000']{opacity:.5}}</style><path d=\"M0 0h5v5z\" fill=\"#ff0000\"/>");
}

#[test]
fn keeps_decimals_that_css_magnifies() {
    assert_unchanged("<style>@media screen{.a{transform:scale(1000)}}</style><path d=\"M.00123.00123H.0169V.0169z\"/>");
    assert_unchanged("<path d=\"M.00123.00123H.0169V.0169z\" style=\"transform:scale(1000)\"/>");
}

#[test]
fn keeps_what_a_prefixed_style_element_shows() {
    assert_unchanged("<svg:style>@media screen{.a{display:inline}}</svg:style><g class=\"a\" display=\"none\"><path d=\"M0 0h5v5z\"/></g>");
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

fn optimize_with_precision(content: &str, precision: usize) -> String {
    let options = OptimizeOptions {
        precision,
        ..Default::default()
    };
    optimize_with_options(&format!("<svg>{content}</svg>"), &options).unwrap()
}

/// Issue #2.
#[test]
fn renames_ids_with_common_prefixes_the_same_way_every_time() {
    let ids = ["SVGID_1", "SVGID_10", "SVGID_100", "hole", "holes"];
    let paths = ids.map(|id| format!(r#"<path d="M0 0h9v9z" id="{id}"/>"#));
    let uses = ids.map(|id| format!(r##"<use href="#{id}"/>"##));
    let input = paths.concat() + &uses.concat();
    let expected = ["a", "b", "c", "d", "e"].map(|id| format!(r##"<use href="#{id}"/>"##));
    for _ in 0..50 {
        let output = optimize_content(&input);
        assert!(output.ends_with(&expected.concat()), "{output}");
    }
}

/// Issue #3.
#[test]
fn keeps_small_scale_factors() {
    for precision in [0, 1, 3] {
        for factor in [".0125", ".0004", ".0000004", "300 .0002"] {
            let input = format!(r#"<path d="M0 0h9v9z" transform="scale({factor})"/>"#);
            assert_eq!(
                optimize_with_precision(&input, precision),
                format!("<svg>{input}</svg>")
            );
        }
    }
    // What is left of cos(90) is noise, not a small factor.
    assert_eq!(
        optimize_content(r#"<text transform="scale(2) rotate(90) scale(2)">a</text>"#),
        r#"<text transform="matrix(0 4 -4 0 0 0)">a</text>"#
    );
}

/// Issue #4.
#[test]
fn rounding_errors_do_not_add_up() {
    let mut d = "M0 10".to_string();
    for i in 1..=60 {
        d += &format!("L{:.4} {}", i as f64 * 3.3334, 10 + i % 2 * 5);
    }
    let output = optimize_with_precision(&format!(r#"<path d="{d}V90"/>"#), 1);
    let d = output.split('"').nth(1).unwrap();
    let numbers = regex::Regex::new(r"[A-Za-z]|-?(\d+\.?\d*|\.\d+)").unwrap();
    // The output is one absolute point, then only relative or absolute lines.
    let (mut command, mut args, mut x, mut points) = ('M', Vec::new(), 0.0, Vec::new());
    for token in numbers.find_iter(d).map(|m| m.as_str()) {
        match token.parse::<f64>() {
            Ok(number) => args.push(number),
            Err(_) => command = token.chars().next().unwrap(),
        }
        if args.len() == 2 || (args.len() == 1 && "vV".contains(command)) {
            match command {
                'M' | 'L' => x = args[0],
                'l' => x += args[0],
                'v' | 'V' => {}
                _ => panic!("unexpected command {command} in {d}"),
            }
            points.push(x);
            args.clear();
        }
    }
    assert_eq!(points.len(), 62);
    for (i, x) in points[..61].iter().enumerate() {
        assert!(
            (x - i as f64 * 3.3334).abs() < 0.0501,
            "point {i} is at {x}"
        );
    }
}

/// Issue #4.
#[test]
fn keeps_more_decimals_in_magnified_content() {
    let path = r#"<path d="M.0201.0203.1804.0512.1007.1909z""#;
    assert_eq!(
        optimize_content(&format!(r#"{path} transform="scale(1000)"/>"#)),
        r#"<path d="M20.1 20.3l160.3 30.9-79.7 139.7z"/>"#
    );
    assert_unchanged(&format!(
        r#"<g transform="scale(1000)">{path}/><circle cx=".1004" cy=".1006" r=".0304"/></g>"#
    ));
    assert_unchanged(&format!(
        r##"<defs>{path} id="a"/></defs><use href="#a" transform="scale(1000)"/>"##
    ));
    assert_eq!(
        optimize_content(
            r#"<g transform="scale(1000)"><path d="M0 0h9v9z" transform="translate(.0204 .0306)"/><path d="M1 0h9v9z"/></g>"#,
        ),
        r#"<g transform="scale(1000)"><path d="M.0204.0306h9v9z"/><path d="M1 0h9v9z"/></g>"#
    );
    // Nested transforms can cancel each other out.
    let output = optimize_content(
        r#"<g transform="scale(1000)"><path d="M1.23456 0h9v9z" transform="scale(.001)"/><path d="M1 0h9v9z"/></g>"#,
    );
    assert!(output.contains("M1.235 0h9"), "{output}");
}

/// Issue #5.
#[test]
fn keeps_defaults_that_override_inherited_values() {
    for attribute in [
        r#"stroke="none""#,
        r#"stroke-width="0""#,
        r#"stroke-width="1""#,
    ] {
        assert_unchanged(&format!(
            r#"<g stroke="red" stroke-width="9"><path d="M20 20h60v60z" {attribute}/><path d="M100 20h60v60"/></g>"#
        ));
    }
}

/// Issue #6.
#[test]
fn keeps_elements_that_stylesheets_select_by_structure() {
    let paths = r#"<path d="M0 0h9v9z"/><path d="M9 0h9v9z"/>"#;
    for selector in ["g path", "g &gt; path", "g rect,path", "* path"] {
        assert_unchanged(&format!(
            "<style>{selector}{{fill:red}}</style><g>{paths}</g>"
        ));
    }
    assert_unchanged(&format!(
        r#"<style>path:nth-child(3){{fill:red}}</style><path d="M0 0h9v9z" display="none"/>{paths}"#
    ));
    assert_unchanged(&format!(
        "<style>g+path{{fill:red}}</style><title>a</title><g/>{paths}"
    ));
    assert_unchanged(&format!(
        r#"<style>#a path{{fill:red}}</style><g id="a">{paths}</g><g id="b"><path d="M9 9h9v9z"/></g>"#
    ));
}

/// Issue #6.
#[test]
fn keeps_attributes_where_stylesheets_expect_them() {
    // On the group, the rule would win over fill="#00f".
    assert_unchanged(
        r##"<style>g{fill:red}</style><g><path d="M0 0h9v9z" fill="#00f"/><path d="M9 0h9v9z" fill="#00f"/></g><g><path d="M9 9h9v9z"/></g>"##,
    );
}

/// Issue #7.
#[test]
fn compact_paths_do_not_grow() {
    assert_unchanged(r#"<path d="M9 9c-.33.33-.77.512-1.236.512a.75.75 0 0 1 1.062 1.06"/>"#);
}

#[test]
fn keeps_namespaces_that_look_like_scripts() {
    let svg = r##"<svg xmlns:xlink="javascript:a"><path d="M0 0h9v9z" id="a"/><use xlink:href="#a"/></svg>"##;
    assert_eq!(optimize(svg), svg);
}

#[track_caller]
fn assert_with_plugin(plugin: &str, input: &str, expected: &str) {
    let options = OptimizeOptions {
        enable: [plugin.to_string()].into(),
        ..Default::default()
    };
    assert_eq!(optimize_with_options(input, &options).unwrap(), expected);
}

#[test]
fn opt_in_plugins() {
    assert_with_plugin(
        "removeXlink",
        r##"<svg xmlns:xlink="http://www.w3.org/1999/xlink"><a xlink:href="b" xlink:show="new"><path d="M0 0h9v9z"/></a><use xlink:href="c.svg" href="d.svg"/></svg>"##,
        r#"<svg><a href="b" target="_blank"><path d="M0 0h9v9z"/></a><use href="d.svg"/></svg>"#,
    );
    let path = r#"<path d="M0 0h9v9z"/>"#;
    for (attributes, expected) in [
        (
            r#"height="9px" viewBox="0 0 8 9" width="8""#,
            r#"height="9" width="8""#,
        ),
        (
            r#"height="9" viewBox="1 0 8 9" width="8""#,
            r#"height="9" viewBox="1 0 8 9" width="8""#,
        ),
        (r#"viewBox="0 0 8 9""#, r#"viewBox="0 0 8 9""#),
    ] {
        assert_with_plugin(
            "removeViewBox",
            &format!("<svg {attributes}>{path}</svg>"),
            &format!("<svg {expected}>{path}</svg>"),
        );
    }
    assert_with_plugin(
        "removeXMLNS",
        &format!(r#"<svg xmlns="http://www.w3.org/2000/svg">{path}</svg>"#),
        &format!("<svg>{path}</svg>"),
    );
}

#[test]
fn removes_paths_off_canvas() {
    let run = |content: &str, expected: &str| {
        assert_with_plugin(
            "removeOffCanvasPaths",
            &format!(r#"<svg viewBox="0 0 20 20">{content}</svg>"#),
            &format!(r#"<svg viewBox="0 0 20 20">{expected}</svg>"#),
        );
    };
    let inside = r#"<path d="M0 0h9v9z"/>"#;
    let outside = r#"<path d="M30 0h9v9z" fill="red"/>"#;
    run(&format!("{inside}{outside}"), inside);
    for content in [
        // The arc and the stroke reach into the image.
        r#"<path d="M25 0a9 9 0 0 0 0 18z" fill="red"/>"#,
        r#"<path d="M22 0v9" stroke="red" stroke-width="9"/>"#,
        r#"<g transform="translate(-30)"><path d="M30 0h9v9z" fill="url(#b)"/><path d="M30 9h9v9z" fill="red"/></g>"#,
    ] {
        run(&format!("{inside}{content}"), &format!("{inside}{content}"));
    }
}

#[test]
fn reuses_paths() {
    let path = r#"d="M0 0c1 2 3 5 9 4s2 7 5 8 1 9 4 2z""#;
    assert_with_plugin(
        "reusePaths",
        &format!(
            r#"<svg><g fill="red"><path {path}/><path d="M50 0h9v9z"/></g><g fill="blue"><path {path}/><path d="M60 0h9v9z"/></g></svg>"#
        ),
        &format!(
            r##"<svg><g fill="red"><path {path} id="a"/><path d="M50 0h9v9z"/></g><g fill="#00f"><use href="#a"/><path d="M60 0h9v9z"/></g></svg>"##
        ),
    );
}

#[test]
fn renaming_ids_does_not_change_colors() {
    let output = optimize_content(
        r##"<linearGradient id="fad"><stop/><stop offset="1" stop-color="red"/></linearGradient><path d="M0 0h9v9z" fill="url(#fad)"/><path d="M9 0h9v9z" fill="#fad"/>"##,
    );
    assert!(output.contains(r##"fill="#fad""##), "{output}");
}

#[test]
fn style_attributes_win_over_stylesheets() {
    let input = r#"<svg><style>path{fill:red}</style><path d="M0 0h9v9z" style="fill:#00f"/><path d="M20 0h9v9z"/></svg>"#;
    assert_with_plugin("convertStyleToAttrs", input, input);
}
