//! Blink check. Experimental: stops a still photo at best, not a video replay.

use opencv::{
    core::{self, Mat, Point, Point2f, Rect, Scalar, Size, Vector},
    highgui, imgcodecs, imgproc,
    objdetect::CascadeClassifier,
    prelude::*,
};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use crate::{camera, detector, enrollment, recognizer};

/// Finds OPEN eyes; it usually misses closed ones.
const EYE_CASCADE: &str = "haarcascade_eye_tree_eyeglasses.xml";
const OPEN_BEFORE: u32 = 3;
const OPEN_AFTER: u32 = 2;
const MAX_CLOSED: Duration = Duration::from_millis(700);
/// Largest nose movement between frames, as a fraction of face width.
const MAX_MOVE: f32 = 0.08;

#[derive(Clone, Copy, PartialEq)]
enum Eyes {
    Open,
    Closed,
    Unsure,
}

/// Looks for open (several frames), closed (briefly), open again.
#[derive(Default)]
struct Blink {
    open_before: u32,
    closed_since: Option<Instant>,
    open_after: u32,
}

impl Blink {
    fn reset(&mut self) {
        *self = Self::default();
    }

    /// Returns true once a whole blink has been seen.
    fn update(&mut self, eyes: Eyes, now: Instant) -> bool {
        if let Some(start) = self.closed_since {
            if self.open_after == 0 && now.duration_since(start) > MAX_CLOSED {
                self.reset(); // eyes hidden or shut too long
                return false;
            }
        }
        match eyes {
            Eyes::Open if self.closed_since.is_some() => self.open_after += 1,
            Eyes::Open => self.open_before += 1,
            Eyes::Closed if self.open_before >= OPEN_BEFORE => {
                self.closed_since.get_or_insert(now);
                self.open_after = 0;
            }
            Eyes::Closed => self.open_before = 0,
            Eyes::Unsure => {}
        }
        self.open_after >= OPEN_AFTER
    }
}

fn eye_is_open(
    cascade: &mut CascadeClassifier,
    gray: &Mat,
    centre: Point2f,
    face_width: i32,
) -> opencv::Result<bool> {
    let side = (face_width as f32 * 0.35) as i32;
    let x = (centre.x as i32 - side / 2).max(0);
    let y = (centre.y as i32 - side / 2).max(0);
    let width = side.min(gray.cols() - x);
    let height = side.min(gray.rows() - y);
    if width < 24 || height < 24 {
        return Ok(false);
    }
    let region = Mat::roi(gray, Rect::new(x, y, width, height))?;
    let mut equalized = Mat::default();
    imgproc::equalize_hist(&region, &mut equalized)?;
    let mut found = Vector::<Rect>::new();
    cascade.detect_multi_scale(
        &equalized,
        &mut found,
        1.05,
        3,
        0,
        Size::new(side / 4, side / 4),
        Size::default(),
    )?;
    Ok(!found.is_empty())
}

/// Saves a mirrored JPEG of the current frame for the lock page.
fn write_preview(path: &Path, frame: &Mat, status: &str) -> opencv::Result<()> {
    let mut mirrored = Mat::default();
    core::flip(frame, &mut mirrored, 1)?;
    imgproc::put_text(
        &mut mirrored,
        status,
        Point::new(10, 30),
        imgproc::FONT_HERSHEY_SIMPLEX,
        0.8,
        Scalar::new(40.0, 220.0, 40.0, 0.0),
        2,
        imgproc::LINE_8,
        false,
    )?;
    let mut jpeg = Vector::<u8>::new();
    imgcodecs::imencode(".jpg", &mirrored, &mut jpeg, &Vector::new())?;
    let temp = path.with_extension("tmp");
    fs::write(&temp, jpeg.as_slice())
        .and_then(|_| fs::rename(&temp, path))
        .map_err(|e| opencv::Error::new(opencv::core::StsError, e.to_string()))
}

pub fn verify_blink(show_window: bool) -> opencv::Result<bool> {
    if !enrollment::template_path().is_file() {
        println!("No enrollment found. Run: rustface enroll");
        return Ok(false);
    }
    let saved = enrollment::load_embeddings()?;
    let preview = std::env::var_os("RUSTFACE_PREVIEW").map(PathBuf::from);
    let started = Instant::now();

    let cascade_path = crate::app_dir().join("models").join(EYE_CASCADE);
    let mut cascade = CascadeClassifier::new(&cascade_path.to_string_lossy())?;
    if cascade.empty()? {
        return Err(opencv::Error::new(
            opencv::core::StsError,
            format!("Eye cascade not found: {EYE_CASCADE}"),
        ));
    }
    let mut detector = detector::FaceDetector::new()?;
    let mut recognizer = recognizer::FaceRecognizer::new()?;
    let mut camera = camera::open_camera()?;
    let window = "RustFace - Blink check (ESC cancels)";
    if show_window {
        highgui::named_window(window, highgui::WINDOW_AUTOSIZE)?;
    }
    println!("Look at the camera, then blink once. This cannot unlock your laptop.");

    let ready = started.elapsed();
    let mut frames = 0u32;
    let mut open_frames = 0u32;
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut blink = Blink::default();
    let mut last_nose: Option<Point2f> = None;
    let mut matched = false;

    while !matched && Instant::now() < deadline {
        let mut frame = camera::read_frame(&mut camera)?;
        frames += 1;
        let faces = detector.detect(&frame)?;
        let mut status = "Show one face";

        if faces.len() == 1 {
            let face = &faces[0];
            let nose = face.landmarks[2];
            let moved = last_nose.is_some_and(|last| {
                (nose.x - last.x).hypot(nose.y - last.y) > MAX_MOVE * face.rect.width as f32
            });
            last_nose = Some(nose);

            let mut gray = Mat::default();
            imgproc::cvt_color(&frame, &mut gray, imgproc::COLOR_BGR2GRAY, 0)?;
            let right = eye_is_open(&mut cascade, &gray, face.landmarks[0], face.rect.width)?;
            let left = eye_is_open(&mut cascade, &gray, face.landmarks[1], face.rect.width)?;
            let eyes = match (right, left) {
                (true, true) => Eyes::Open,
                (false, false) => Eyes::Closed,
                _ => Eyes::Unsure,
            };
            status = match eyes {
                Eyes::Open => "Eyes open - blink once",
                Eyes::Closed => "Eyes closed",
                Eyes::Unsure => "Hold still",
            };

            // Recognition is the slow step: run it on every 5th open-eyed frame,
            // and on every one after the eyes have closed.
            let check = eyes == Eyes::Open
                && (open_frames % 5 == 0 || blink.closed_since.is_some());
            if eyes == Eyes::Open {
                open_frames += 1;
            }
            let stranger = check && {
                let live = recognizer.embed(&frame, face)?;
                let best = saved
                    .iter()
                    .map(|s| recognizer::cosine(s, &live))
                    .fold(-1.0, f32::max);
                best < recognizer::THRESHOLD
            };

            if moved || stranger {
                blink.reset();
                open_frames = 0;
                status = if stranger { "Not recognised" } else { "Hold still" };
            } else {
                matched = blink.update(eyes, Instant::now());
            }
        } else {
            blink.reset();
            open_frames = 0;
            last_nose = None;
        }

        if let Some(path) = &preview {
            let _ = write_preview(path, &frame, status); // a skipped frame is fine
        }
        if !show_window {
            continue;
        }
        imgproc::put_text(
            &mut frame,
            status,
            Point::new(10, 25),
            imgproc::FONT_HERSHEY_SIMPLEX,
            0.7,
            Scalar::new(40.0, 220.0, 40.0, 0.0),
            2,
            imgproc::LINE_8,
            false,
        )?;
        highgui::imshow(window, &frame)?;
        if highgui::wait_key(1)? & 0xff == 27 {
            break;
        }
    }

    let checked = started.elapsed() - ready;
    eprintln!(
        "Ready in {:.1}s, then {frames} frames in {:.1}s",
        ready.as_secs_f32(),
        checked.as_secs_f32()
    );
    camera.release()?;
    if show_window {
        highgui::destroy_all_windows()?;
    }
    println!(
        "{}",
        if matched {
            "MATCH (recognised and blinked)"
        } else {
            "NO MATCH (no blink from your face within 10 seconds, or cancelled)"
        }
    );
    Ok(matched)
}
