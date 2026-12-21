use std::str::FromStr;

/// The size of a terminal cell, in pixels: what every picture is fitted to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Cell {
    pub width: u32,
    pub height: u32,
}

impl FromStr for Cell {
    type Err = String;

    /// `WIDTHxHEIGHT`; a panic cannot come of it, the error names what was given.
    fn from_str(text: &str) -> Result<Self, String> {
        let invalid = || format!("a cell is `WIDTHxHEIGHT` in pixels, not `{text}`");
        let (width, height) = text.split_once(['x', 'X', '*']).ok_or_else(invalid)?;
        let parse = |part: &str| part.trim().parse::<u32>().map_err(|e| e.to_string());
        Ok(Self {
            width: parse(width)?,
            height: parse(height)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Cell;

    #[test]
    fn a_cell_is_width_by_height() {
        assert_eq!(
            "14x31".parse::<Cell>(),
            Ok(Cell {
                width: 14,
                height: 31
            })
        );
        assert_eq!(
            " 14 X 31 ".parse::<Cell>(),
            Ok(Cell {
                width: 14,
                height: 31
            })
        );
    }

    #[test]
    fn what_is_not_a_cell_is_said() {
        assert!("14".parse::<Cell>().is_err());
        assert!("a x b".parse::<Cell>().is_err());
    }
}
