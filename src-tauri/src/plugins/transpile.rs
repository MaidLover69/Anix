//! TypeScript payloads are turned into JavaScript before they are run, as Seanime does.

use oxc_allocator::Allocator;
use oxc_codegen::Codegen;
use oxc_parser::Parser;
use oxc_semantic::SemanticBuilder;
use oxc_span::SourceType;
use oxc_transformer::{TransformOptions, Transformer};
use std::path::Path;

const MAX_REPORTED_ERRORS: usize = 3;

fn summarize<T: std::fmt::Display>(stage: &str, problems: impl Iterator<Item = T>) -> String {
    let lines: Vec<String> = problems
        .take(MAX_REPORTED_ERRORS)
        .map(|problem| problem.to_string())
        .collect();
    format!("TypeScript {} failed: {}", stage, lines.join("; "))
}

/// Strips the types from a TypeScript payload and rewrites the constructs that have no
/// JavaScript form (enums, namespaces, parameter properties). The payload is treated as a
/// script, so a top-level `class Provider` stays a global declaration.
pub fn typescript_to_javascript(source: &str) -> Result<String, String> {
    if let Some(reason) = too_deep(source) {
        return Err(format!("TypeScript parsing failed: {}", reason));
    }
    // The parser and transformer recurse once per nesting level, so the work gets a stack of its
    // own, far larger than the blocking pool's, while the depth check above bounds the need.
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .name("anix-transpile".to_string())
            .stack_size(TRANSPILE_STACK_BYTES)
            .spawn_scoped(scope, || transpile(source))
            .map_err(|e| format!("TypeScript conversion could not start: {}", e))?
            .join()
            .unwrap_or_else(|_| Err("TypeScript conversion failed unexpectedly".to_string()))
    })
}

/// Stack for the transpiler thread. Only the pages a payload really needs are ever touched.
const TRANSPILE_STACK_BYTES: usize = 256 * 1024 * 1024;
/// Deepest bracket nesting accepted; real extensions stay far below it.
const MAX_NESTING: usize = 400;
/// Longest run of prefix operators or chained binary operators accepted (`!!!!x`, `1+1+1+…`).
const MAX_OPERATOR_RUN: usize = 4000;

/// Cheap lexical check, run before parsing: bracket depth and operator chains deeper than any
/// real extension. Brackets inside strings and comments count too, which only makes it stricter.
fn too_deep(source: &str) -> Option<&'static str> {
    let (mut depth, mut run) = (0usize, 0usize);
    for byte in source.bytes() {
        match byte {
            b'(' | b'[' | b'{' => {
                depth += 1;
                run = 0;
                if depth > MAX_NESTING {
                    return Some("the code is nested too deeply");
                }
            }
            b')' | b']' | b'}' => {
                depth = depth.saturating_sub(1);
                run = 0;
            }
            // Statement and expression boundaries end a chain.
            b';' | b',' | b'\n' => run = 0,
            b'!' | b'~' | b'+' | b'-' | b'*' | b'/' | b'%' | b'|' | b'&' | b'^' | b'<' | b'>' | b'=' | b'?' | b':' => {
                run += 1;
                if run > MAX_OPERATOR_RUN {
                    return Some("an expression has too many chained operators");
                }
            }
            _ => {}
        }
    }
    None
}

fn transpile(source: &str) -> Result<String, String> {
    let allocator = Allocator::default();
    let source_type = SourceType::ts().with_script(true);

    let parsed = Parser::new(&allocator, source, source_type).parse();
    if !parsed.diagnostics.is_empty() {
        return Err(summarize("parsing", parsed.diagnostics.iter()));
    }
    let mut program = parsed.program;

    let semantic = SemanticBuilder::new()
        .with_excess_capacity(2.0)
        .with_enum_eval(true)
        .build(&program);
    let scoping = semantic.semantic.into_scoping();

    let options = TransformOptions::default();
    let transformed = Transformer::new(&allocator, Path::new("plugin.ts"), &options)
        .build_with_scoping(scoping, &mut program);
    if !transformed.diagnostics.is_empty() {
        return Err(summarize("conversion", transformed.diagnostics.iter()));
    }

    Ok(Codegen::new().build(&program).code)
}
