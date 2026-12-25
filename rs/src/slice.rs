use crate::*;

impl<E> Terminal for &[E] {
    fn at_end(&self) -> bool {
        self.len() == 0
    }
}

pub fn satisfy<'a, E: 'a>(test: impl Fn(&'a E) -> bool + Clone) -> impl Parser<&'a [E], &'a E> {
    move |input: &'a [E]| {
        if let Some(elem) = input.get(0) {
            if test(elem) {
                ok(&input[1..], elem)
            } else {
                err!(NoMatch, input, 0)
            }
        } else {
            err!(EOF, input, 0)
        }
    }
}

pub fn eq<'a, E: PartialEq + Clone + 'a>(model: E) -> impl Parser<&'a [E], &'a E> {
    satisfy(move |e| *e == model)
}

pub fn one_of<'a, E: PartialEq + Clone + 'a>(models: Vec<E>) -> impl Parser<&'a [E], &'a E> {
    satisfy(move |e| models.contains(e))
}

#[macro_export]
macro_rules! one_of {
    ($($models:expr),* $(,)?) => {
        $crate::slice::one_of(vec![$($models),+])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_eq() {
        let vec = vec![1, 3, 2];
        let parser = one_of!(1, 2, 3).many1().end();
        let output = parser.parse(&vec);
        assert!(output.is_ok())
    }
}
