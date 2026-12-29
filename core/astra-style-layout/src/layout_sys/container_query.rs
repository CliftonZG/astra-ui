//! Container query breakpoint evaluator for responsive components independent of viewport width.

/// Named component-level size class derived from a container's own allocated width.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ContainerSizeClass {
    Compact,
    Medium,
    Expanded,
    Wide,
}

/// Configurable width thresholds for classifying a container.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContainerBreakpoints {
    pub medium_min: f32,
    pub expanded_min: f32,
    pub wide_min: f32,
}

impl Default for ContainerBreakpoints {
    fn default() -> Self {
        Self {
            medium_min: 480.0,
            expanded_min: 760.0,
            wide_min: 1120.0,
        }
    }
}

impl ContainerBreakpoints {
    /// Classifies `width` into a [`ContainerSizeClass`].
    #[must_use]
    pub fn classify(self, width: f32) -> ContainerSizeClass {
        if width >= self.wide_min {
            ContainerSizeClass::Wide
        } else if width >= self.expanded_min {
            ContainerSizeClass::Expanded
        } else if width >= self.medium_min {
            ContainerSizeClass::Medium
        } else {
            ContainerSizeClass::Compact
        }
    }

    /// Computes a clamped column count given a minimum desired column width.
    #[must_use]
    pub fn columns_for(width: f32, min_col_width: f32, max_cols: usize) -> usize {
        if min_col_width <= 0.0 || width <= 0.0 || max_cols == 0 {
            return 1;
        }
        ((width / min_col_width).floor() as usize).clamp(1, max_cols)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_widths_and_column_counts() {
        let bp = ContainerBreakpoints::default();
        assert_eq!(bp.classify(320.0), ContainerSizeClass::Compact);
        assert_eq!(bp.classify(500.0), ContainerSizeClass::Medium);
        assert_eq!(bp.classify(800.0), ContainerSizeClass::Expanded);
        assert_eq!(bp.classify(1280.0), ContainerSizeClass::Wide);
        assert_eq!(ContainerBreakpoints::columns_for(900.0, 220.0, 6), 4);
    }
}
