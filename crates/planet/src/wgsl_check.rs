pub fn browser_faults(source: &str) -> Vec<String> {
    source
        .match_indices("fn ")
        .filter(|(at, _)| source[..*at].chars().next_back().is_none_or(|before| before.is_whitespace()))
        .filter_map(|(at, _)| {
            let ahead = &source[..at];
            let from = ahead.rfind(['}', ';']).map_or(0, |end| end + 1);
            let is_entry = ["@vertex", "@fragment", "@compute"].iter().any(|stage| ahead[from..].contains(stage));
            let signature = source[at..].split('{').next().unwrap_or_default();
            (!is_entry && signature.contains('@')).then(|| format!("{} is not an entry point and has an attribute in its signature", signature.trim()))
        })
        .collect()
}

pub fn assert_browser_accepts(name: &str, source: &str) {
    let faults = browser_faults(source);
    assert!(faults.is_empty(), "{name}: {faults:?}");
}

#[test]
fn an_attribute_on_a_plain_function_is_a_fault_and_on_an_entry_point_is_not() {
    let entry = "struct V { @location(0) a: f32, }\n@fragment\nfn fs(in: V) -> @location(0) vec4<f32> { return helper(in); }\n";
    assert!(browser_faults(&format!("{entry}fn helper(in: V) -> vec4<f32> {{ return vec4<f32>(in.a); }}")).is_empty());
    assert_eq!(browser_faults(&format!("{entry}fn helper(in: V) -> @location(0) vec4<f32> {{ return vec4<f32>(in.a); }}")).len(), 1);
}
