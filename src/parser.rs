use std::fmt::{Display, Formatter};

#[derive(Copy, Clone, Debug)]
pub struct Loc(pub usize, pub usize);

impl Display for Loc {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "L{}C{}", self.0, self.1)
    }
}

#[derive(Debug)]
pub struct Lines(Vec<usize>);

impl Lines {
    pub fn for_str(input: &str) -> Self {
        Self(input.chars().enumerate().filter_map(|(idx, c)| if c == '\n' {
            Some(idx)
        } else {
            None
        }).collect())
    }

    pub fn convert_loc(&self, idx: usize) -> Loc {
        let partition = self.0.partition_point(|line_end| idx > *line_end);
        if partition == 0 {
            Loc(1, idx + 1)
        } else {
            Loc(partition + 1, idx - self.0[partition - 1])
        }
    }
}
