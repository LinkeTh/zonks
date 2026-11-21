//! Element ids of one SVG that stay unique when diagram ids repeat or look
//! like the ids the renderer derives from them.
use std::collections::HashSet;

/// One SVG's id allocator. Ids taken from the source (a task's or node's
/// own id) are [`reserve`](Self::reserve)d before any id is handed out, so
/// a derived id (`{task}-text`) or a repeat's suffix (`-2`) never takes an
/// id a later element is entitled to; the first [`claim`](Self::claim) of
/// a reserved id gets it as is.
#[derive(Debug, Default)]
pub struct Ids {
    reserved: HashSet<String>,
    used: HashSet<String>,
}

impl Ids {
    pub fn new() -> Self {
        Self::default()
    }

    /// Marks `id` as one an element claims as written.
    pub fn reserve(&mut self, id: impl Into<String>) {
        self.reserved.insert(id.into());
    }

    /// The id of an element whose id comes from the source: `id` itself the
    /// first time, else the first `{id}-2`, `{id}-3`, ... that is neither
    /// used nor reserved.
    pub fn claim(&mut self, id: &str) -> String {
        if self.used.insert(id.to_owned()) {
            return id.to_owned();
        }
        self.fresh(id)
    }

    /// An id the renderer derives (`{task}-text`): `id` when it is neither
    /// used nor reserved, else the first free `{id}-2`, `{id}-3`, ...
    pub fn derive(&mut self, id: &str) -> String {
        if !self.reserved.contains(id) && self.used.insert(id.to_owned()) {
            return id.to_owned();
        }
        self.fresh(id)
    }

    fn fresh(&mut self, base: &str) -> String {
        (2u64..)
            .map(|n| format!("{base}-{n}"))
            .find(|c| !self.reserved.contains(c) && !self.used.contains(c))
            .inspect(|c| {
                self.used.insert(c.clone());
            })
            .expect("an unused suffix")
    }
}

#[cfg(test)]
mod tests {
    use super::Ids;

    #[test]
    fn repeats_and_derived_ids_never_take_a_reserved_id() {
        let mut ids = Ids::new();
        for id in ["a", "a", "a-2", "x", "x-text"] {
            ids.reserve(id);
        }
        assert_eq!(ids.claim("a"), "a");
        assert_eq!(ids.claim("a"), "a-3");
        assert_eq!(ids.claim("a-2"), "a-2");
        assert_eq!(ids.derive("x-text"), "x-text-2");
        assert_eq!(ids.claim("x"), "x");
        assert_eq!(ids.claim("x-text"), "x-text");
        assert_eq!(ids.derive("a-text"), "a-text");
        assert_eq!(ids.derive("a-text"), "a-text-2");
    }

    /// Random id lists over a small alphabet of look-alike ids: every
    /// allocated id is unique, and every first occurrence keeps its id.
    #[test]
    fn allocated_ids_are_unique_fuzz() {
        let atoms = ["a", "a-2", "a-3", "a-text", "a-text-2", "b", "a-2-2", "-text", "text"];
        let mut state = 0x2545_f491_4f6c_dd1du64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for _ in 0..2000 {
            let n = (next() % 12) as usize;
            let list: Vec<&str> = (0..n).map(|_| atoms[(next() % atoms.len() as u64) as usize]).collect();
            let mut ids = Ids::new();
            for id in &list {
                ids.reserve(*id);
            }
            let mut all = vec![];
            let mut firsts = std::collections::HashSet::new();
            for id in &list {
                let got = ids.claim(id);
                if firsts.insert(*id) {
                    assert_eq!(&got, id, "{list:?}");
                }
                all.push(got);
                if next() % 2 == 0 {
                    all.push(ids.derive(&format!("{id}-text")));
                }
            }
            let unique: std::collections::HashSet<_> = all.iter().collect();
            assert_eq!(unique.len(), all.len(), "{list:?} -> {all:?}");
        }
    }
}
