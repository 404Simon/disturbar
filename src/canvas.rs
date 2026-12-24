use crate::font;

type Pixel = [u8; 4];

const BACKGROUND: Pixel = [28, 28, 28, 230];
const FOREGROUND: Pixel = [235, 235, 235, 255];
const TRANSPARENT: Pixel = [0; 4];

const SCALE: usize = 2;
const ADVANCE: usize = (font::COLUMNS + 1) * SCALE;
const LINE_HEIGHT: usize = 7 * SCALE;
const SIDE_PADDING: usize = 14;
const SECTION_GAP: usize = 24;
const ELLIPSIS: &str = "...";

#[derive(Debug, PartialEq, Eq)]
pub struct BarText {
    pub left: String,
    pub center: String,
    pub right: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Frame {
    Hidden,
    Bar(BarText),
}

pub struct Canvas {
    width: usize,
    height: usize,
    pixels: Vec<Pixel>,
}

impl Canvas {
    pub fn render(width: usize, height: usize, frame: &Frame) -> Self {
        match frame {
            Frame::Hidden => Self::filled(width, height, TRANSPARENT),
            Frame::Bar(text) => Self::bar(width, height, text),
        }
    }

    pub fn as_bytes(&self) -> &[u8] {
        self.pixels.as_flattened()
    }

    fn bar(width: usize, height: usize, text: &BarText) -> Self {
        let mut canvas = Self::filled(width, height, BACKGROUND);
        let right_x = width
            .saturating_sub(SIDE_PADDING + text_width(&text.right))
            .max(SIDE_PADDING);
        canvas.draw_text(SIDE_PADDING, &text.left);
        canvas.draw_text(right_x, &text.right);

        let center_start = SIDE_PADDING + text_width(&text.left) + SECTION_GAP;
        let center_end = right_x.saturating_sub(SECTION_GAP);
        if let Some((x, center)) = fit_center(&text.center, width, center_start, center_end) {
            canvas.draw_text(x, &center);
        }
        canvas
    }

    fn filled(width: usize, height: usize, color: Pixel) -> Self {
        Self {
            width,
            height,
            pixels: vec![color; width * height],
        }
    }

    fn draw_text(&mut self, x: usize, text: &str) {
        let y = self.height.saturating_sub(LINE_HEIGHT) / 2;
        for (index, glyph) in text.chars().filter_map(font::glyph).enumerate() {
            for (row, bits) in glyph.into_iter().enumerate() {
                for column in 0..font::COLUMNS {
                    if bits & (1 << (font::COLUMNS - 1 - column)) != 0 {
                        self.fill_square(x + index * ADVANCE + column * SCALE, y + row * SCALE);
                    }
                }
            }
        }
    }

    fn fill_square(&mut self, x: usize, y: usize) {
        for row in self.pixels.chunks_exact_mut(self.width).skip(y).take(SCALE) {
            row.iter_mut()
                .skip(x)
                .take(SCALE)
                .for_each(|pixel| *pixel = FOREGROUND);
        }
    }
}

fn text_width(text: &str) -> usize {
    text.chars().count() * ADVANCE
}

fn fit_center(text: &str, width: usize, start: usize, end: usize) -> Option<(usize, String)> {
    let capacity = end.checked_sub(start)? / ADVANCE;
    let fitted = if text.chars().count() <= capacity {
        text.to_owned()
    } else {
        let kept = capacity
            .checked_sub(ELLIPSIS.len())
            .filter(|kept| *kept > 0)?;
        text.chars()
            .take(kept)
            .chain(ELLIPSIS.chars())
            .collect::<String>()
    };
    let fitted_width = text_width(&fitted);
    let x = (width.saturating_sub(fitted_width) / 2).clamp(start, end - fitted_width);
    Some((x, fitted))
}

#[cfg(test)]
mod tests {
    use super::{BarText, Canvas, fit_center};

    #[test]
    fn center_is_centered_when_it_fits() {
        assert_eq!(
            fit_center("SONG", 400, 100, 300),
            Some((176, "SONG".to_owned()))
        );
    }

    #[test]
    fn center_stays_between_the_sections() {
        assert_eq!(
            fit_center("SONG NAME", 400, 20, 160),
            Some((52, "SONG NAME".to_owned()))
        );
    }

    #[test]
    fn long_center_is_truncated() {
        assert_eq!(
            fit_center("ABCDEFGHIJ", 60, 0, 60),
            Some((0, "AB...".to_owned()))
        );
        assert_eq!(fit_center("ABCDEFGHIJ", 60, 0, 36), None);
    }

    #[test]
    fn center_without_room_is_dropped() {
        assert_eq!(fit_center("SONG", 100, 80, 20), None);
        assert_eq!(fit_center("", 100, 80, 20), None);
    }

    #[test]
    fn oversized_text_is_clipped() {
        let text = BarText {
            left: "[1] 2 3 4 5".to_owned(),
            center: "SONG".to_owned(),
            right: "MEM 1.0 GiB".to_owned(),
        };
        assert_eq!(Canvas::bar(31, 9, &text).as_bytes().len(), 31 * 9 * 4);
    }
}
