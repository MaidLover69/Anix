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

