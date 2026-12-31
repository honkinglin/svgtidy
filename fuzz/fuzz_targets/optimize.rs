//! Optimizing must never panic or hang. For well-formed input the output has to be well-formed
//! too, and optimizing it again must not make it larger. (It may still get smaller, when one
//! removal makes another one possible. The corpus in tests/ is checked for equality.)

#![no_main]

use libfuzzer_sys::fuzz_target;
use svgtidy::optimize_with_options;
use svgtidy::pipeline::OptimizeOptions;

fuzz_target!(|input: &str| {
    // `:d` is not a valid name with namespaces, but roxmltree takes it for `d`.
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if (c.is_whitespace() || c == '<') && chars.peek() == Some(&':') {
            return;
        }
    }

    let options = OptimizeOptions::default();
    let Ok(output) = optimize_with_options(input, &options) else {
        return;
    };

    if !parse(input).is_ok_and(|doc| {
        doc.root_element().has_tag_name("svg")
            || doc
                .root_element()
                .has_tag_name(("http://www.w3.org/2000/svg", "svg"))
    }) {
        return;
    }
    if let Err(error) = parse(&output) {
        panic!("the output is not well-formed: {error}\n{output}");
    }

    let again = optimize_with_options(&output, &options).expect("the output can be parsed");
    assert!(
        again.len() <= output.len(),
        "optimizing twice gives a larger result:\n{output}\n{again}"
    );
});

fn parse(xml: &str) -> Result<roxmltree::Document<'_>, roxmltree::Error> {
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    roxmltree::Document::parse_with_options(xml, options)
}
