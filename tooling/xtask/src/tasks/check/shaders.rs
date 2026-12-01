//! Requires the three hand-written gpui shader backends to stay in step.
//!
//! The same rendering primitives are implemented three times: `gpui_wgpu` in
//! WGSL, `gpui_windows` in HLSL, and `gpui_apple` in MSL. MSL cannot drift on
//! layout, because its struct declarations come from a header generated out of
//! the Rust types; the other two are written by hand against those same
//! `#[repr(C)]` structs. Nothing compiled the three in one job, so a struct
//! field or a helper added to one backend and forgotten in another stayed
//! invisible until that platform rendered: upstream shipped gradient dithering
//! to HLSL and MSL only (`5228ca61fe`), and the WGSL backend never got it.
//!
//! Three rules, each of them a drift that happened or was one edit away:
//!
//! - A struct declared in both WGSL and HLSL must carry the same field names in
//!   the same order, because both mirror the same Rust type.
//! - A helper defined in both HLSL and MSL must also be defined in WGSL, so a
//!   shared fix cannot land in two backends and miss the third.
//! - Every `vs_*`/`fs_*` entry point named in `wgpu_renderer.rs` must be
//!   declared in the WGSL sources, or the pipeline fails when it is built.

use std::collections::{BTreeMap, BTreeSet};

use anyhow::{Result, bail};

const WGSL: &str = "crates/gpui_wgpu/src/shaders.wgsl";
const WGSL_SUBPIXEL: &str = "crates/gpui_wgpu/src/shaders_subpixel.wgsl";
const HLSL: &str = "crates/gpui_windows/src/shaders.hlsl";
const MSL: &str = "crates/gpui_apple/src/shaders.metal";
const WGPU_PIPELINES: &str = "crates/gpui_wgpu/src/wgpu_renderer.rs";

/// Structs that mirror a Rust type, so both hand-written backends must declare
/// them. The field comparison below also covers any other struct the two files
/// happen to share, but only this list catches one deleted from both.
const MIRRORED_STRUCTS: &[&str] = &[
    "AtlasBounds",
    "AtlasTextureId",
    "AtlasTile",
    "Background",
    "Bounds",
    "Corners",
    "Edges",
    "Hsla",
    "LinearColorStop",
    "MonochromeSprite",
    "PathSprite",
    "PolychromeSprite",
    "Quad",
    "Shadow",
    "TransformationMatrix",
    "Underline",
];

/// HLSL and MSL spell the Oklab conversion `srgb_to_oklab`/`oklab_to_srgb` and
/// run it on encoded sRGB, while WGSL's `linear_srgb_to_oklab`-side pair works
/// on linear input. The naming differs on purpose, so requiring the WGSL names
/// to match would demand a rename that changes no behaviour and hides the split
/// this gate exists to surface.
const OKLAB_SPLIT: &[&str] = &["oklab_to_srgb", "srgb_to_oklab"];

/// Keywords that can start a line and be followed by a parenthesis without
/// declaring a function.
const NOT_A_TYPE: &[&str] = &[
    "return", "if", "for", "while", "switch", "else", "do", "vertex", "fragment", "kernel",
    "inline", "static", "constant",
];

pub fn check() -> Result<()> {
    check_at(&super::Repo::discover()?)
}

/// The gate, rooted at an injected repository.
pub fn check_at(repo: &super::Repo) -> Result<()> {
    let wgsl = repo.read(WGSL)?;
    let wgsl_subpixel = repo.read(WGSL_SUBPIXEL)?;
    let hlsl = repo.read(HLSL)?;
    let msl = repo.read(MSL)?;
    let pipelines = repo.read(WGPU_PIPELINES)?;

    let findings: Vec<String> = struct_drift(&wgsl, &hlsl)
        .into_iter()
        .chain(helper_drift(&wgsl, &hlsl, &msl))
        .chain(entry_point_drift(&wgsl, &wgsl_subpixel, &pipelines))
        .collect();

    if findings.is_empty() {
        return Ok(());
    }
    bail!(
        "the gpui shader backends disagree:\n{}",
        findings.join("\n")
    )
}

fn struct_drift(wgsl: &str, hlsl: &str) -> Vec<String> {
    let wgsl_structs = structs(wgsl, Dialect::Wgsl);
    let hlsl_structs = structs(hlsl, Dialect::C);

    let mut findings = Vec::new();
    for name in MIRRORED_STRUCTS {
        if !wgsl_structs.contains_key(*name) {
            findings.push(format!(
                "`{name}` mirrors a Rust struct but is missing from {WGSL}"
            ));
        }
        if !hlsl_structs.contains_key(*name) {
            findings.push(format!(
                "`{name}` mirrors a Rust struct but is missing from {HLSL}"
            ));
        }
    }

    for (name, wgsl_fields) in &wgsl_structs {
        let Some(hlsl_fields) = hlsl_structs.get(name) else {
            continue;
        };
        if wgsl_fields != hlsl_fields {
            findings.push(format!(
                "`{name}` has different fields: {WGSL} declares {wgsl_fields:?}, \
                 {HLSL} declares {hlsl_fields:?}"
            ));
        }
    }
    findings
}

fn helper_drift(wgsl: &str, hlsl: &str, msl: &str) -> Vec<String> {
    let wgsl_functions = functions(wgsl, Dialect::Wgsl);
    let hlsl_functions = functions(hlsl, Dialect::C);
    let msl_functions = functions(msl, Dialect::C);

    let shared: Vec<&String> = hlsl_functions.intersection(&msl_functions).collect();
    // An empty intersection means the scan stopped recognising the files, not
    // that the backends agree, so this fails instead of passing silently.
    if shared.is_empty() {
        return vec![format!(
            "no helper function is defined by both {HLSL} and {MSL}; the scan is stale"
        )];
    }

    shared
        .into_iter()
        .filter(|name| !OKLAB_SPLIT.contains(&name.as_str()))
        .filter(|name| !wgsl_functions.contains(*name))
        .map(|name| format!("`{name}` is defined by {HLSL} and {MSL} but not by {WGSL}"))
        .collect()
}

fn entry_point_drift(wgsl: &str, wgsl_subpixel: &str, pipelines: &str) -> Vec<String> {
    let declared: BTreeSet<String> = entry_points(wgsl)
        .into_iter()
        .chain(entry_points(wgsl_subpixel))
        .collect();
    let referenced = rust_entry_points(pipelines);
    // Same reasoning as `helper_drift`: finding nothing means the scan lost the
    // file, and the gate must not turn into a no-op that still reports success.
    if referenced.is_empty() {
        return vec![format!(
            "no `vs_*`/`fs_*` entry point was found in {WGPU_PIPELINES}; the scan is stale"
        )];
    }

    referenced
        .into_iter()
        .filter(|name| !declared.contains(name))
        .map(|name| {
            format!("{WGPU_PIPELINES} builds a pipeline for `{name}`, which the WGSL sources do not declare")
        })
        .collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Dialect {
    Wgsl,
    /// HLSL and MSL: `type name;` with optional `[[attributes]]`.
    C,
}

/// Declared structs mapped to their field names, in declaration order.
fn structs(source: &str, dialect: Dialect) -> BTreeMap<String, Vec<String>> {
    let source = strip_comments(source);
    let mut out = BTreeMap::new();
    let mut rest = source.as_str();

    while let Some(start) = rest.find("struct ") {
        let after = &rest[start + "struct ".len()..];
        let Some(open) = after.find('{') else {
            break;
        };
        let Some(name) = identifier(&after[..open]) else {
            rest = &after[open..];
            continue;
        };
        let Some(close) = matching_brace(&after[open..]) else {
            break;
        };
        let body = &after[open + 1..open + close];
        out.insert(name.to_owned(), fields(body, dialect));
        rest = &after[open + close + 1..];
    }
    out
}

fn fields(body: &str, dialect: Dialect) -> Vec<String> {
    match dialect {
        Dialect::Wgsl => body
            .lines()
            .filter_map(|line| {
                let (name, _) = line.split_once(':')?;
                let name = strip_annotations(name);
                identifier(&name).map(str::to_owned)
            })
            .collect(),
        Dialect::C => body
            .split(';')
            .filter_map(|declaration| {
                let cleaned = strip_annotations(declaration);
                // Drop the array suffix so `colors[2]` reads as `colors`.
                let declaration = cleaned.split('[').next().unwrap_or_default();
                // Drop trailing semantics, which HLSL writes as `name : SV_x`.
                let declaration = declaration.split(':').next().unwrap_or_default();
                let name = declaration.split_whitespace().last()?;
                identifier(name).map(str::to_owned)
            })
            .collect(),
    }
}

/// Top-level helper functions. Entry points are excluded: their names differ
/// between the backends (`vs_quad` against `quad_vertex`), so they are governed
/// by the pipeline references instead.
fn functions(source: &str, dialect: Dialect) -> BTreeSet<String> {
    let source = strip_comments(source);
    let mut out = BTreeSet::new();

    for line in source.lines() {
        let line = line.trim_start();
        match dialect {
            Dialect::Wgsl => {
                let Some(rest) = line.strip_prefix("fn ") else {
                    continue;
                };
                if let Some(name) = identifier(rest) {
                    out.insert(name.to_owned());
                }
            }
            Dialect::C => {
                let Some(open) = line.find('(') else {
                    continue;
                };
                let head: Vec<&str> = line[..open].split_whitespace().collect();
                let [type_name, name] = head[..] else {
                    continue;
                };
                if NOT_A_TYPE.contains(&type_name) || !is_identifier(type_name) {
                    continue;
                }
                if let Some(name) = identifier(name) {
                    out.insert(name.to_owned());
                }
            }
        }
    }
    out
}

/// Entry points the WGSL sources declare. The `@vertex`/`@fragment` marker and
/// the `fn` may share a line, so the scan finds the marker and then the next
/// `fn`, rather than assuming a layout.
fn entry_points(source: &str) -> BTreeSet<String> {
    let source = strip_comments(source);
    let mut out = BTreeSet::new();
    let mut rest = source.as_str();

    while let Some(offset) = rest.find('@') {
        let after = &rest[offset..];
        if !(after.starts_with("@vertex") || after.starts_with("@fragment")) {
            rest = &after[1..];
            continue;
        }
        let Some(declaration_offset) = after.find("fn ") else {
            break;
        };
        let declaration = &after[declaration_offset + "fn ".len()..];
        if let Some(name) = identifier(declaration) {
            out.insert(name.to_owned());
        }
        rest = declaration;
    }
    out
}

/// Entry point names the Rust renderer asks for.
fn rust_entry_points(source: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut rest = source;

    while let Some(start) = rest.find('"') {
        let after = &rest[start + 1..];
        let Some(end) = after.find('"') else {
            break;
        };
        let literal = &after[..end];
        // A bare `"vs_"` is a prefix used to build a name, not a name.
        if (literal.starts_with("vs_") || literal.starts_with("fs_"))
            && literal.len() > "vs_".len()
            && is_identifier(literal)
        {
            out.insert(literal.to_owned());
        }
        rest = &after[end + 1..];
    }
    out
}

fn strip_comments(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut chars = source.chars().peekable();

    while let Some(c) = chars.next() {
        if c == '/' && chars.peek() == Some(&'*') {
            chars.next();
            let mut previous = '\0';
            for c in chars.by_ref() {
                if previous == '*' && c == '/' {
                    break;
                }
                previous = c;
            }
        } else if c == '/' && chars.peek() == Some(&'/') {
            for c in chars.by_ref() {
                if c == '\n' {
                    out.push('\n');
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Removes `[[...]]` (HLSL/MSL) and `@attribute(...)` (WGSL) annotations.
fn strip_annotations(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;

    loop {
        let bracket = rest.find("[[");
        let attribute = rest.find('@');
        match (bracket, attribute) {
            (Some(bracket), attribute) if attribute.is_none_or(|attribute| bracket < attribute) => {
                out.push_str(&rest[..bracket]);
                match rest[bracket..].find("]]") {
                    Some(end) => rest = &rest[bracket + end + 2..],
                    None => return out,
                }
            }
            (_, Some(attribute)) => {
                out.push_str(&rest[..attribute]);
                let after = &rest[attribute + 1..];
                let name_end = after
                    .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                    .unwrap_or(after.len());
                let mut tail = &after[name_end..];
                if tail.starts_with('(') {
                    tail = match tail.find(')') {
                        Some(end) => &tail[end + 1..],
                        None => return out,
                    };
                }
                rest = tail;
            }
            _ => {
                out.push_str(rest);
                return out;
            }
        }
    }
}

fn matching_brace(source: &str) -> Option<usize> {
    let mut depth = 0usize;
    for (index, c) in source.char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

/// The identifier that starts `text`, if any.
fn identifier(text: &str) -> Option<&str> {
    let text = text.trim_start();
    let end = text
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(text.len());
    (end > 0).then(|| &text[..end])
}

fn is_identifier(text: &str) -> bool {
    identifier(text) == Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WGSL_FIXTURE: &str = r#"
struct Bounds {
    origin: vec2<f32>,
    size: vec2<f32>,
}

struct QuadVarying {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) color: vec4<f32>,
}

fn quad_sdf(point: vec2<f32>) -> f32 {
    return point.x;
}

@vertex
fn vs_quad() -> QuadVarying {
    var out = QuadVarying();
    return out;
}
"#;

    const HLSL_FIXTURE: &str = r#"
struct Bounds {
    float2 origin;
    float2 size;
};

struct LinearColorStop {
    Hsla color;
    float percentage;
};

float4 distance_from_clip_rect(float2 unit_vertex, Bounds bounds);
float quad_sdf(float2 point) {
    return point.x;
}

vertex QuadVertexOutput quad_vertex(uint id [[vertex_id]]) {
    QuadVertexOutput out;
    return out;
}
"#;

    #[test]
    fn reads_wgsl_struct_fields_in_order() {
        let structs = structs(WGSL_FIXTURE, Dialect::Wgsl);
        assert_eq!(structs["Bounds"], ["origin", "size"]);
        assert_eq!(structs["QuadVarying"], ["position", "color"]);
    }

    #[test]
    fn reads_c_struct_fields_in_order() {
        let structs = structs(HLSL_FIXTURE, Dialect::C);
        assert_eq!(structs["Bounds"], ["origin", "size"]);
        assert_eq!(structs["LinearColorStop"], ["color", "percentage"]);
    }

    #[test]
    fn reads_helpers_but_not_entry_points() {
        let functions = functions(HLSL_FIXTURE, Dialect::C);
        assert!(functions.contains("quad_sdf"));
        assert!(functions.contains("distance_from_clip_rect"));
        assert!(!functions.contains("quad_vertex"));
    }

    #[test]
    fn reads_wgsl_entry_points() {
        let entry_points = entry_points(WGSL_FIXTURE);
        assert_eq!(entry_points.len(), 1);
        assert!(entry_points.contains("vs_quad"));
    }

    #[test]
    fn reports_a_field_that_stopped_matching() {
        let wgsl = WGSL_FIXTURE;
        let hlsl = HLSL_FIXTURE.replace("    float2 size;\n", "");
        let findings = struct_drift(wgsl, &hlsl);
        assert!(
            findings
                .iter()
                .any(|finding| finding.contains("`Bounds` has different fields")),
            "{findings:?}"
        );
    }

    #[test]
    fn reports_a_mirrored_struct_that_vanished() {
        let findings = struct_drift(WGSL_FIXTURE, HLSL_FIXTURE);
        assert!(
            findings
                .iter()
                .any(|finding| finding.contains("`Quad` mirrors a Rust struct")),
            "{findings:?}"
        );
    }

    #[test]
    fn reports_a_helper_missing_from_wgsl() {
        let findings = helper_drift(WGSL_FIXTURE, HLSL_FIXTURE, HLSL_FIXTURE);
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(
            findings[0].contains("`distance_from_clip_rect`"),
            "{findings:?}"
        );
    }

    #[test]
    fn ignores_the_oklab_split() {
        let hlsl = "float4 srgb_to_oklab(float4 color) { return color; }\n";
        assert!(helper_drift("", hlsl, hlsl).is_empty());
    }

    #[test]
    fn reports_an_entry_point_the_shader_does_not_declare() {
        let pipelines = r#"create_pipeline("quad", "vs_quad", "fs_quad", ...);"#;
        let findings = entry_point_drift(WGSL_FIXTURE, "", pipelines);
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0].contains("`fs_quad`"), "{findings:?}");
    }

    #[test]
    fn reads_an_entry_point_whose_marker_shares_the_line() {
        let source = "@vertex fn vs_inline() -> void {}";
        assert!(entry_points(source).contains("vs_inline"));
    }

    #[test]
    fn ignores_a_bare_entry_point_prefix() {
        let pipelines = r#"let name = format!("vs_{}", kind);"#;
        assert!(rust_entry_points(pipelines).is_empty());
    }

    #[test]
    fn fails_when_the_helper_scan_finds_nothing() {
        let findings = helper_drift("", "", "");
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0].contains("the scan is stale"), "{findings:?}");
    }

    #[test]
    fn fails_when_the_entry_point_scan_finds_nothing() {
        let findings = entry_point_drift("", "", "");
        assert_eq!(findings.len(), 1, "{findings:?}");
        assert!(findings[0].contains("the scan is stale"), "{findings:?}");
    }
}
