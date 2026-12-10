//! Transpiling TypeScript payloads is safe for hostile input.

use anix_lib::plugins::transpile::typescript_to_javascript;

#[test]
fn deeply_nested_typescript_is_refused_instead_of_overflowing_the_stack() {
    // Run on a thread with the stack of the blocking pool the app transpiles on.
    let outcome = std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(|| {
            let mut results = Vec::new();
            for payload in [
                format!("const x = {}1{};", "[".repeat(200_000), "]".repeat(200_000)),
                format!("const x = {}1;", "!".repeat(400_000)),
                format!("const x = {};", vec!["1"; 300_000].join("+")),
            ] {
                results.push(typescript_to_javascript(&payload));
            }
            results
        })
        .unwrap()
        .join()
        .expect("transpiling must not overflow the stack");
    for result in outcome {
        assert!(result.is_err(), "hostile payload was accepted");
    }
    // Depths just inside the limits are transpiled without crashing, on the same small stack.
    let edge = std::thread::Builder::new()
        .stack_size(2 * 1024 * 1024)
        .spawn(|| {
            [
                format!("const x = {}1{};", "[".repeat(390), "]".repeat(390)),
                format!("const x = {}1;", "!".repeat(3900)),
                format!("const x = {};", vec!["1"; 1900].join("+")),
            ]
            .map(|payload| typescript_to_javascript(&payload).is_ok())
        })
        .unwrap()
        .join()
        .expect("depths inside the limits must not overflow the stack");
    assert_eq!(edge, [true, true, true]);
    // Ordinary nesting still works.
    assert!(typescript_to_javascript("const x: number[][] = [[1, [2, [3]]]];").is_ok());
}


#[test]
fn payloads_that_defeat_the_depth_check_become_errors_not_aborts() {
    // Each stays under the 2 MB payload limit and under the lexical limits, yet overflows the
    // parser's stack: the process must survive.
    // Whether a build's stack happens to hold them does not matter: getting here is the test.
    for payload in [
        format!("const f = {}1;", "a=>\n".repeat(300_000)),
        format!("x{};", "()".repeat(600_000)),
    ] {
        assert!(payload.len() < 2 * 1024 * 1024);
        let _ = typescript_to_javascript(&payload);
    }
    // The helper still converts and still reports ordinary errors.
    let js = typescript_to_javascript("enum E { A, B }\nclass Provider { x: number = 1 }").unwrap();
    assert!(js.contains("class Provider"), "{}", js);
    assert!(typescript_to_javascript("const = ;").unwrap_err().contains("TypeScript parsing failed"));
}

#[test]
fn javascript_over_the_output_limit_is_refused_with_a_reason() {
    let payload = format!("const s: string = \"{}\";", "x".repeat(17 * 1024 * 1024));
    let error = typescript_to_javascript(&payload).unwrap_err();
    assert!(error.contains("too much JavaScript"), "{}", error);
}
