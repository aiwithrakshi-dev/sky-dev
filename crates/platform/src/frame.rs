use std::{collections::HashMap, ops::Range, time::SystemTime};

use image::{RgbImage, codecs::jpeg::JpegEncoder, imageops};

use crate::{Display, Part, PlatformError, Point, Rect, Result};

/// One picture of one display.
#[derive(Debug, Clone)]
pub struct Frame {
    pub display: Display,
    pub captured_at: SystemTime,
    image: RgbImage,
}

impl Frame {
    /// Builds a frame from the format both systems capture in: blue, green,
    /// red, unused. Rows may have padding, which is `stride` minus the pixels.
    pub fn from_bgra(
        display: Display,
        width: u32,
        height: u32,
        stride: usize,
        bytes: &[u8],
    ) -> Result<Self> {
        let row_length = width as usize * 4;
        let invalid = || PlatformError::system("Screen capture", "the picture was incomplete");
        if row_length == 0 || stride < row_length {
            return Err(invalid());
        }

        let mut pixels = Vec::with_capacity(width as usize * height as usize * 3);
        for row in bytes.chunks(stride).take(height as usize) {
            let row = row.get(..row_length).ok_or_else(invalid)?;
            for [blue, green, red, _] in row.as_chunks().0 {
                pixels.extend_from_slice(&[*red, *green, *blue]);
            }
        }
        Ok(Self {
            display,
            captured_at: SystemTime::now(),
            image: RgbImage::from_raw(width, height, pixels).ok_or_else(invalid)?,
        })
    }

    #[must_use]
    pub fn size(&self) -> (u32, u32) {
        self.image.dimensions()
    }

    /// Red, green and blue at a pixel, or `None` outside the picture.
    #[must_use]
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 3]> {
        self.image.get_pixel_checked(x, y).map(|pixel| pixel.0)
    }

    /// Paints a part of the screen black.
    pub fn black_out(&mut self, area: Rect) {
        let (columns, rows) = self.pixels_of(area, true);
        for y in rows {
            for x in columns.clone() {
                self.image.put_pixel(x, y, image::Rgb([0; 3]));
            }
        }
    }

    /// Paints over everything that must not be seen. `parts` are from back to
    /// front, and `pictures` are the own ones of windows, by their numbers.
    /// Without one, that part is black.
    pub fn show_only(&mut self, parts: &[(Rect, Part)], pictures: &HashMap<u64, Self>) {
        const BLACK: u8 = 0;
        const SCREEN: u8 = 1;
        let (width, height) = self.size();
        let map = self.map();
        let mut shown = vec![BLACK; width as usize * height as usize];
        let mut own: Vec<&Self> = Vec::new();
        for (area, part) in parts {
            let source = match part {
                Part::Screen => SCREEN,
                Part::Black => BLACK,
                Part::Window(window) => pictures
                    .get(window)
                    .and_then(|picture| {
                        own.push(picture);
                        u8::try_from(own.len()).ok()?.checked_add(SCREEN)
                    })
                    .unwrap_or(BLACK),
            };
            let (columns, rows) = self.pixels_of(*area, source != SCREEN);
            for y in rows {
                let row = y as usize * width as usize;
                let place = row + columns.start as usize..row + columns.end as usize;
                if let Some(place) = shown.get_mut(place) {
                    place.fill(source);
                }
            }
        }
        for (y, row) in (0..height).zip(shown.chunks(width as usize)) {
            for (x, source) in (0..width).zip(row).filter(|(_, source)| **source != SCREEN) {
                let picture = source
                    .checked_sub(SCREEN + 1)
                    .and_then(|index| own.get(usize::from(index)));
                let pixel = picture.and_then(|picture| {
                    let there = map.to_screen(Point::new(x.into(), y.into()))?;
                    let at = picture.map().to_frame(there)?;
                    picture.pixel(at.x as u32, at.y as u32)
                });
                self.image
                    .put_pixel(x, y, image::Rgb(pixel.unwrap_or_default()));
            }
        }
    }

    /// The columns and rows of the picture that show a part of the screen.
    /// `whole` also takes in the pixels that show only a bit of it.
    fn pixels_of(&self, area: Rect, whole: bool) -> (Range<u32>, Range<u32>) {
        let map = self.map();
        let range = |start: f64, end: f64, screen: (f64, f64), picture: u32| {
            let edge = |position: f64| {
                ((position - screen.0) * f64::from(picture) / screen.1)
                    .clamp(0.0, f64::from(picture))
            };
            let (start, end) = if whole {
                (edge(start).floor(), edge(end).ceil())
            } else {
                (edge(start).ceil(), edge(end).floor())
            };
            start as u32..end.max(start) as u32
        };
        let Rect {
            x,
            y,
            width,
            height,
        } = map.bounds;
        (
            range(area.x, area.x + area.width, (x, width), map.width),
            range(area.y, area.y + area.height, (y, height), map.height),
        )
    }

    /// A copy whose longer edge is at most `longest_edge` pixels.
    #[must_use]
    pub fn downscaled(&self, longest_edge: u32) -> Self {
        let (width, height) = self.size();
        let (new_width, new_height) = fit_within(width, height, longest_edge);
        let image = if (new_width, new_height) == (width, height) {
            self.image.clone()
        } else {
            imageops::thumbnail(&self.image, new_width, new_height)
        };
        Self {
            display: self.display.clone(),
            captured_at: self.captured_at,
            image,
        }
    }

    /// `quality` goes from 1 to 100.
    pub fn to_jpeg(&self, quality: u8) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.image
            .write_with_encoder(JpegEncoder::new_with_quality(&mut bytes, quality))
            .map_err(|error| PlatformError::system("Compressing the picture", error))?;
        Ok(bytes)
    }

    #[must_use]
    pub fn map(&self) -> FrameMap {
        let (width, height) = self.size();
        FrameMap {
            bounds: self.display.bounds,
            width,
            height,
        }
    }
}

/// Fits a size inside a square, keeping its shape. Never enlarges.
#[must_use]
pub fn fit_within(width: u32, height: u32, longest_edge: u32) -> (u32, u32) {
    let longest = width.max(height);
    if longest <= longest_edge {
        return (width, height);
    }
    let shrink = f64::from(longest_edge) / f64::from(longest);
    let scale = |edge: u32| ((f64::from(edge) * shrink).round() as u32).max(1);
    (scale(width), scale(height))
}

/// Converts between pixels of a picture and positions on the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameMap {
    pub bounds: Rect,
    pub width: u32,
    pub height: u32,
}

impl FrameMap {
    /// The middle of a picture pixel, on the screen. `None` if the pixel is
    /// outside the picture.
    #[must_use]
    pub fn to_screen(&self, pixel: Point) -> Option<Point> {
        let picture = Rect::new(0.0, 0.0, f64::from(self.width), f64::from(self.height));
        picture.contains(pixel).then(|| {
            Point::new(
                self.bounds.x + (pixel.x + 0.5) * self.bounds.width / picture.width,
                self.bounds.y + (pixel.y + 0.5) * self.bounds.height / picture.height,
            )
        })
    }

    /// The picture pixel that shows a screen position. `None` if this display
    /// does not show it.
    #[must_use]
    pub fn to_frame(&self, position: Point) -> Option<Point> {
        self.bounds.contains(position).then(|| {
            let pixel = |offset: f64, screen: f64, picture: u32| {
                (offset * f64::from(picture) / screen).floor()
            };
            Point::new(
                pixel(position.x - self.bounds.x, self.bounds.width, self.width),
                pixel(position.y - self.bounds.y, self.bounds.height, self.height),
            )
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn display(bounds: Rect, scale: f64) -> Display {
        Display {
            id: 1,
            name: "Test".into(),
            bounds,
            scale,
            primary: true,
        }
    }

    #[test]
    fn coordinates_survive_the_round_trip_at_every_scaling() {
        // Name, bounds in screen units, captured size in pixels.
        let cases = [
            (
                "Windows 100%",
                Rect::new(0.0, 0.0, 1920.0, 1080.0),
                (1920, 1080),
            ),
            (
                "Windows 125%",
                Rect::new(0.0, 0.0, 2560.0, 1440.0),
                (2560, 1440),
            ),
            (
                "Windows 150%",
                Rect::new(0.0, 0.0, 2880.0, 1800.0),
                (2880, 1800),
            ),
            (
                "Windows 200%",
                Rect::new(0.0, 0.0, 3840.0, 2160.0),
                (3840, 2160),
            ),
            (
                "Windows, left of main",
                Rect::new(-2560.0, -300.0, 2560.0, 1440.0),
                (2560, 1440),
            ),
            (
                "Mac 100%",
                Rect::new(0.0, 0.0, 1920.0, 1080.0),
                (1920, 1080),
            ),
            (
                "Mac 125%",
                Rect::new(0.0, 0.0, 2048.0, 1152.0),
                (2560, 1440),
            ),
            (
                "Mac 150%",
                Rect::new(0.0, 0.0, 1920.0, 1200.0),
                (2880, 1800),
            ),
            ("Mac 200%", Rect::new(0.0, 0.0, 1512.0, 982.0), (3024, 1964)),
            (
                "Mac 200%, above main",
                Rect::new(200.0, -1080.0, 1920.0, 1080.0),
                (3840, 2160),
            ),
        ];
        for (name, bounds, (width, height)) in cases {
            for longest_edge in [u32::MAX, 1280, 640] {
                let (width, height) = fit_within(width, height, longest_edge);
                let map = FrameMap {
                    bounds,
                    width,
                    height,
                };
                let (right, bottom) = (f64::from(width) - 1.0, f64::from(height) - 1.0);
                for pixel in [
                    Point::new(0.0, 0.0),
                    Point::new(right, 0.0),
                    Point::new(0.0, bottom),
                    Point::new(right, bottom),
                    Point::new((right / 3.0).floor(), (bottom / 7.0).floor()),
                ] {
                    let position = map.to_screen(pixel).unwrap();
                    assert!(
                        bounds.contains(position),
                        "{name}: {pixel:?} → {position:?}"
                    );
                    assert_eq!(map.to_frame(position), Some(pixel), "{name} at {width}");
                }
            }
        }
    }

    #[test]
    fn known_positions_map_exactly() {
        // A 4K display at 200%, sent at 1280 pixels: each pixel covers 3×3.
        let map = FrameMap {
            bounds: Rect::new(0.0, 0.0, 3840.0, 2160.0),
            width: 1280,
            height: 720,
        };
        assert_eq!(
            map.to_screen(Point::new(100.0, 50.0)),
            Some(Point::new(301.5, 151.5))
        );
        // A Mac at 200%: positions are points, half the pixels.
        let map = FrameMap {
            bounds: Rect::new(0.0, 0.0, 1512.0, 982.0),
            width: 3024,
            height: 1964,
        };
        assert_eq!(
            map.to_frame(Point::new(756.0, 491.0)),
            Some(Point::new(1512.0, 982.0))
        );
    }

    #[test]
    fn positions_outside_are_refused() {
        let map = FrameMap {
            bounds: Rect::new(-1920.0, 0.0, 1920.0, 1080.0),
            width: 1280,
            height: 720,
        };
        for pixel in [
            Point::new(-1.0, 0.0),
            Point::new(1280.0, 0.0),
            Point::new(0.0, 720.0),
            Point::new(f64::NAN, 0.0),
        ] {
            assert_eq!(map.to_screen(pixel), None, "{pixel:?}");
        }
        assert_eq!(map.to_frame(Point::new(0.0, 10.0)), None);
        assert!(map.to_frame(Point::new(-1.0, 10.0)).is_some());
    }

    #[test]
    fn sizes_keep_their_shape() {
        for (size, edge, expected) in [
            ((1920, 1080), 1280, (1280, 720)),
            ((1080, 1920), 1280, (720, 1280)),
            ((800, 600), 1280, (800, 600)),
            ((5000, 2), 1280, (1280, 1)),
        ] {
            assert_eq!(fit_within(size.0, size.1, edge), expected);
        }
    }

    #[test]
    fn padded_rows_and_colour_order_are_handled() {
        // Two pixels wide, two rows, four bytes of padding after the first
        // row. The last row has no padding, as some drivers do.
        let bytes = [
            1, 2, 3, 255, 4, 5, 6, 255, 0, 0, 0, 0, //
            7, 8, 9, 255, 10, 11, 12, 255,
        ];
        let frame = Frame::from_bgra(
            display(Rect::new(0.0, 0.0, 2.0, 2.0), 1.0),
            2,
            2,
            12,
            &bytes,
        )
        .unwrap();
        assert_eq!(frame.pixel(0, 0), Some([3, 2, 1]));
        assert_eq!(frame.pixel(1, 1), Some([12, 11, 10]));
        assert_eq!(frame.pixel(2, 0), None);
        assert!(frame.to_jpeg(80).unwrap().starts_with(&[0xFF, 0xD8]));
    }

    #[test]
    fn hidden_areas_are_black_and_nothing_else_is() {
        // A display left of the main one, at 200 percent on a Mac.
        let screen = display(Rect::new(-10.0, 0.0, 10.0, 10.0), 2.0);
        let mut frame = Frame::from_bgra(screen, 20, 20, 80, &[255; 1600]).unwrap();
        frame.black_out(Rect::new(-8.0, 2.0, 3.0, 4.0));
        // Partly and completely outside.
        frame.black_out(Rect::new(-2.0, 8.0, 50.0, 50.0));
        frame.black_out(Rect::new(5.0, 5.0, 5.0, 5.0));
        for y in 0..20 {
            for x in 0..20 {
                let hidden = ((4..10).contains(&x) && (4..12).contains(&y)) || (x >= 16 && y >= 16);
                let expected = if hidden { [0; 3] } else { [255; 3] };
                assert_eq!(frame.pixel(x, y), Some(expected), "{x}, {y}");
            }
        }
    }

    #[test]
    fn incomplete_pictures_are_refused() {
        let screen = || display(Rect::new(0.0, 0.0, 2.0, 2.0), 1.0);
        assert!(Frame::from_bgra(screen(), 2, 2, 8, &[0; 8]).is_err());
        assert!(Frame::from_bgra(screen(), 2, 2, 4, &[0; 16]).is_err());
        assert!(Frame::from_bgra(screen(), 0, 0, 0, &[]).is_err());
    }

    #[test]
    fn only_what_may_be_seen_stays_in_a_picture() {
        const WHITE: [u8; 3] = [255; 3];
        const GREY: [u8; 3] = [90; 3];
        // Two pixels of the picture for each unit of the screen.
        let screen = display(Rect::new(0.0, 0.0, 10.0, 10.0), 2.0);
        let picture = || Frame::from_bgra(screen.clone(), 20, 20, 80, &[255; 1600]).unwrap();
        // The own picture of a window.
        let window = display(Rect::new(2.0, 2.0, 6.0, 6.0), 2.0);
        let own = Frame::from_bgra(window, 12, 12, 48, &[90; 576]).unwrap();
        let pictures = HashMap::from([(7, own)]);

        let mut frame = picture();
        frame.show_only(
            &[
                (Rect::new(0.0, 0.0, 10.0, 10.0), Part::Black),
                (Rect::new(2.0, 2.0, 6.0, 6.0), Part::Screen),
                // A message comes in.
                (Rect::new(6.0, 6.0, 4.0, 4.0), Part::Black),
                // Something shines through these, and there is a picture of one.
                (Rect::new(2.0, 2.0, 2.0, 2.0), Part::Window(7)),
                (Rect::new(6.0, 2.0, 2.0, 2.0), Part::Window(8)),
            ],
            &pictures,
        );
        for (x, y, color) in [
            (3, 3, [0; 3]),
            (4, 4, GREY),
            (7, 7, GREY),
            (8, 8, WHITE),
            (11, 11, WHITE),
            (12, 12, [0; 3]),
            (11, 4, WHITE),
            (12, 4, [0; 3]),
            (16, 8, [0; 3]),
            (19, 19, [0; 3]),
        ] {
            assert_eq!(frame.pixel(x, y), Some(color), "{x}, {y}");
        }

        // Where the own picture of a window ends, there is nothing.
        let mut frame = picture();
        let all = Rect::new(0.0, 0.0, 10.0, 10.0);
        frame.show_only(&[(all, Part::Window(7))], &pictures);
        assert_eq!(frame.pixel(1, 1), Some([0; 3]));
        assert_eq!(frame.pixel(10, 10), Some(GREY));

        // Without anything that may be seen, it is black.
        frame.show_only(&[], &HashMap::new());
        assert!((0..20).all(|x| (0..20).all(|y| frame.pixel(x, y) == Some([0; 3]))));
        let mut frame = picture();
        frame.show_only(&[(all, Part::Screen)], &HashMap::new());
        assert!((0..20).all(|x| (0..20).all(|y| frame.pixel(x, y) == Some(WHITE))));
    }
}
