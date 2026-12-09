use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pass {
    pub name: String,
    pub reads: Vec<String>,
    pub writes: Vec<String>,
}

pub fn order(passes: &[Pass]) -> Result<Vec<String>, String> {
    let mut producer: BTreeMap<&str, usize> = BTreeMap::new();
    for (i, p) in passes.iter().enumerate() {
        for w in &p.writes {
            if producer.insert(w.as_str(), i).is_some() {
                return Err(format!("resource {w} has two writers"));
            }
        }
    }
    let mut indeg = vec![0usize; passes.len()];
    let mut edges: Vec<Vec<usize>> = vec![Vec::new(); passes.len()];
    for (i, p) in passes.iter().enumerate() {
        for r in &p.reads {
            match producer.get(r.as_str()) {
                Some(&j) if j != i => {
                    edges[j].push(i);
                    indeg[i] += 1;
                }
                Some(_) => {}
                None => return Err(format!("pass {} reads {r} that no pass writes", p.name)),
            }
        }
    }
    let mut ready: Vec<usize> = (0..passes.len()).filter(|&i| indeg[i] == 0).collect();
    let mut out = Vec::new();
    while !ready.is_empty() {
        ready.sort_by(|a, b| passes[*b].name.cmp(&passes[*a].name));
        let i = ready.pop().unwrap();
        out.push(passes[i].name.clone());
        for &k in &edges[i] {
            indeg[k] -= 1;
            if indeg[k] == 0 {
                ready.push(k);
            }
        }
    }
    if out.len() != passes.len() {
        return Err("pass graph has a cycle".to_owned());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pass(name: &str, reads: &[&str], writes: &[&str]) -> Pass {
        Pass { name: name.to_owned(), reads: reads.iter().map(|s| (*s).to_owned()).collect(), writes: writes.iter().map(|s| (*s).to_owned()).collect() }
    }

    #[test]
    fn passes_run_in_dependency_order() {
        let passes = vec![
            pass("post", &["lit"], &["final"]),
            pass("shadow", &[], &["depth"]),
            pass("lit", &["depth"], &["lit"]),
        ];
        assert_eq!(order(&passes).unwrap(), vec!["shadow", "lit", "post"]);
    }

    #[test]
    fn a_cycle_a_double_writer_and_a_missing_read_are_refused() {
        let cycle = vec![pass("a", &["y"], &["x"]), pass("b", &["x"], &["y"])];
        assert!(order(&cycle).unwrap_err().contains("cycle"));
        let double = vec![pass("a", &[], &["x"]), pass("b", &[], &["x"])];
        assert!(order(&double).unwrap_err().contains("two writers"));
        let missing = vec![pass("a", &["ghost"], &["x"])];
        assert!(order(&missing).unwrap_err().contains("ghost"));
    }
}
