//! Semantic typographic scale and [`TypographyExt`] styling helper for GPUI.
//!
//! # Example
//!
//! ```rust,no_run
//! # use gpui::*;
//! use pleasant_gpui::typography::{TextRole, TypographyExt};
//!
//! let heading = div()
//!     .text_role(TextRole::Title)
//!     .child("Settings");
//! # let _ = heading;
//! ```

use gpui::{FontWeight, Rems, Styled};

use crate::utils::rem_scale::spx;

/// Semantic typographic roles defining font size, weight, and line height.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum TextRole {
    /// Captions, tooltips, title-bar subtitles, and timestamps (`12px` / `NORMAL` / `16px`).
    Caption,
    /// Floating labels in text boxes and badges (`12px` / `SEMIBOLD` / `16px`).
    CaptionStrong,
    /// Primary body copy and standard controls (`14px` / `NORMAL` / `20px`).
    #[default]
    Body,
    /// Card headers and emphasized body labels (`14px` / `SEMIBOLD` / `20px`).
    BodyStrong,
    /// Section subheadings and dialog titles (`18px` / `SEMIBOLD` / `24px`).
    Subtitle,
    /// Page headings (`24px` / `SEMIBOLD` / `32px`).
    Title,
    /// Large welcome screens and dashboards (`32px` / `BOLD` / `40px`).
    TitleLarge,
    /// Counters, key figures, and display headlines (`48px` / `BOLD` / `56px`).
    Display,
}

/// Resolved font size, weight, and line height metrics for a [`TextRole`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextStyleSpec {
    pub size: Rems,
    pub weight: FontWeight,
    pub line_height: Rems,
}

impl TextRole {
    /// Returns the [`TextStyleSpec`] associated with this role.
    pub const fn spec(self) -> TextStyleSpec {
        match self {
            Self::Caption => TextStyleSpec {
                size: spx(12.0),
                weight: FontWeight::NORMAL,
                line_height: spx(16.0),
            },
            Self::CaptionStrong => TextStyleSpec {
                size: spx(12.0),
                weight: FontWeight::SEMIBOLD,
                line_height: spx(16.0),
            },
            Self::Body => TextStyleSpec {
                size: spx(14.0),
                weight: FontWeight::NORMAL,
                line_height: spx(20.0),
            },
            Self::BodyStrong => TextStyleSpec {
                size: spx(14.0),
                weight: FontWeight::SEMIBOLD,
                line_height: spx(20.0),
            },
            Self::Subtitle => TextStyleSpec {
                size: spx(18.0),
                weight: FontWeight::SEMIBOLD,
                line_height: spx(24.0),
            },
            Self::Title => TextStyleSpec {
                size: spx(24.0),
                weight: FontWeight::SEMIBOLD,
                line_height: spx(32.0),
            },
            Self::TitleLarge => TextStyleSpec {
                size: spx(32.0),
                weight: FontWeight::BOLD,
                line_height: spx(40.0),
            },
            Self::Display => TextStyleSpec {
                size: spx(48.0),
                weight: FontWeight::BOLD,
                line_height: spx(56.0),
            },
        }
    }

    /// Returns the scaled font size (`Rems`) for this role.
    pub const fn size(self) -> Rems {
        self.spec().size
    }

    /// Returns the [`FontWeight`] for this role.
    pub const fn weight(self) -> FontWeight {
        self.spec().weight
    }

    /// Returns the scaled line height (`Rems`) for this role.
    pub const fn line_height(self) -> Rems {
        self.spec().line_height
    }
}

/// Extension trait applying semantic [`TextRole`] styles to any GPUI [`Styled`] element.
pub trait TypographyExt: Styled + Sized {
    /// Applies the font size, weight, and line height of `role`.
    fn text_role(self, role: TextRole) -> Self {
        let spec = role.spec();
        self.text_size(spec.size)
            .font_weight(spec.weight)
            .line_height(spec.line_height)
    }

    /// Applies [`TextRole::Caption`] (`12px` / `NORMAL` / `16px`).
    fn caption_style(self) -> Self {
        self.text_role(TextRole::Caption)
    }

    /// Applies [`TextRole::CaptionStrong`] (`12px` / `SEMIBOLD` / `16px`).
    fn caption_strong_style(self) -> Self {
        self.text_role(TextRole::CaptionStrong)
    }

    /// Applies [`TextRole::Body`] (`14px` / `NORMAL` / `20px`).
    fn body_style(self) -> Self {
        self.text_role(TextRole::Body)
    }

    /// Applies [`TextRole::BodyStrong`] (`14px` / `SEMIBOLD` / `20px`).
    fn body_strong_style(self) -> Self {
        self.text_role(TextRole::BodyStrong)
    }

    /// Applies [`TextRole::Subtitle`] (`18px` / `SEMIBOLD` / `24px`).
    fn subtitle_style(self) -> Self {
        self.text_role(TextRole::Subtitle)
    }

    /// Applies [`TextRole::Title`] (`24px` / `SEMIBOLD` / `32px`).
    fn title_style(self) -> Self {
        self.text_role(TextRole::Title)
    }

    /// Applies [`TextRole::TitleLarge`] (`32px` / `BOLD` / `40px`).
    fn title_large_style(self) -> Self {
        self.text_role(TextRole::TitleLarge)
    }

    /// Applies [`TextRole::Display`] (`48px` / `BOLD` / `56px`).
    fn display_style(self) -> Self {
        self.text_role(TextRole::Display)
    }
}

impl<T: Styled + Sized> TypographyExt for T {}

#[cfg(test)]
mod tests {
    use super::TextRole;
    use crate::utils::rem_scale::spx;
    use gpui::FontWeight;

    #[test]
    fn roles_match_typographic_scale() {
        let cases = [
            (TextRole::Caption, 12.0, FontWeight::NORMAL, 16.0),
            (TextRole::CaptionStrong, 12.0, FontWeight::SEMIBOLD, 16.0),
            (TextRole::Body, 14.0, FontWeight::NORMAL, 20.0),
            (TextRole::BodyStrong, 14.0, FontWeight::SEMIBOLD, 20.0),
            (TextRole::Subtitle, 18.0, FontWeight::SEMIBOLD, 24.0),
            (TextRole::Title, 24.0, FontWeight::SEMIBOLD, 32.0),
            (TextRole::TitleLarge, 32.0, FontWeight::BOLD, 40.0),
            (TextRole::Display, 48.0, FontWeight::BOLD, 56.0),
        ];

        for (role, size, weight, line_height) in cases {
            let spec = role.spec();
            assert_eq!(spec.size, spx(size));
            assert_eq!(spec.weight, weight);
            assert_eq!(spec.line_height, spx(line_height));
            assert_eq!(role.size(), spx(size));
            assert_eq!(role.weight(), weight);
            assert_eq!(role.line_height(), spx(line_height));
        }
    }
}
