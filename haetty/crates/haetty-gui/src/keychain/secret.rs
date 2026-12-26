use zeroize::{Zeroize, Zeroizing};

pub struct Secret(Zeroizing<Vec<u8>>);

impl Secret {
    pub fn new(bytes: Vec<u8>) -> Secret {
        Secret(Zeroizing::new(bytes))
    }

    pub fn from_typed(text: &mut String) -> Secret {
        let bytes = std::mem::take(text).into_bytes();
        text.zeroize();
        Secret::new(bytes)
    }

    pub fn expose(&self) -> &[u8] {
        &self.0
    }

    #[cfg(test)]
    pub(super) fn copy(&self) -> Secret {
        Secret::new(self.0.to_vec())
    }
}

pub struct Typed(Zeroizing<String>);

impl Default for Typed {
    fn default() -> Typed {
        Typed::new()
    }
}

impl Typed {
    const FIRST: usize = 128;

    pub fn new() -> Typed {
        Typed(Zeroizing::new(String::with_capacity(Typed::FIRST)))
    }

    pub fn push_str(&mut self, s: &str) {
        let need = self.0.len() + s.len();
        if need > self.0.capacity() {
            let mut next = Zeroizing::new(String::with_capacity(need.max(self.0.capacity() * 2)));
            next.push_str(&self.0);
            next.push_str(s);
            self.0 = next;
        } else {
            self.0.push_str(s);
        }
    }

    pub fn pop(&mut self) -> bool {
        self.0.pop().is_some()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    #[cfg(test)]
    pub fn clear(&mut self) {
        self.0.zeroize();
    }

    pub fn into_secret(mut self) -> Secret {
        Secret::from_typed(&mut self.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_typed_takes_the_bytes_and_empties_the_string() {
        let mut s = String::from("hunter2");
        let secret = Secret::from_typed(&mut s);
        assert!(s.is_empty());
        assert!(secret.expose() == b"hunter2");
    }

    #[test]
    fn typed_grows_pops_clears_and_turns_into_a_secret() {
        let mut t = Typed::new();
        assert!(t.is_empty());
        for _ in 0..100 {
            t.push_str("ab");
        }
        assert!(t.pop());
        let mut expected = "ab".repeat(100);
        expected.pop();
        t.push_str("é");
        expected.push('é');
        let secret = t.into_secret();
        assert!(secret.expose() == expected.as_bytes());

        let mut u = Typed::default();
        u.push_str("x");
        u.clear();
        assert!(u.is_empty());
        assert!(!u.pop());
    }
}
