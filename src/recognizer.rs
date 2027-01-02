//! Face recognition with OpenCV's SFace model.
//! Experimental: there is no liveness check, so a photo can pass. NOT for login.

use opencv::{
    core::{Mat, Ptr},
    highgui,
    objdetect::FaceRecognizerSF,
    prelude::*,
};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use crate::{camera, detector, enrollment};

const MODEL_FILE: &str = "face_recognition_sface_2021dec.onnx";
/// Cosine threshold from OpenCV's SFace sample. Not calibrated for this camera.
pub const THRESHOLD: f32 = 0.363;
const VERIFY_FRAMES: usize = 10;

pub struct FaceRecognizer {
    model: Ptr<FaceRecognizerSF>,
}

fn error(message: impl Into<String>) -> opencv::Error {
    opencv::Error::new(opencv::core::StsError, message.into())
}

impl FaceRecognizer {
    pub fn new() -> opencv::Result<Self> {
        let path = crate::app_dir().join("models").join(MODEL_FILE);
        if !path.is_file() {
            return Err(error(format!("SFace model not found: {}", path.display())));
        }
        let path = path.to_str().ok_or_else(|| error("Model path is not valid UTF-8"))?;
        Ok(Self {
            model: FaceRecognizerSF::create(path, "", 0, 0)?,
        })
    }

    /// Straightens the face using its landmarks and returns its embedding.
    pub fn embed(&mut self, frame: &Mat, face: &detector::Face) -> opencv::Result<Vec<f32>> {
        // Same column layout as YuNet: box, five landmarks, score.
        let mut row = [0f32; 15];
        row[0] = face.rect.x as f32;
        row[1] = face.rect.y as f32;
        row[2] = face.rect.width as f32;
        row[3] = face.rect.height as f32;
        for (i, point) in face.landmarks.iter().enumerate() {
            row[4 + 2 * i] = point.x;
            row[5 + 2 * i] = point.y;
        }
        row[14] = face.score;
        let row = Mat::from_slice_2d(&[row])?;

        let mut aligned = Mat::default();
        self.model.align_crop(frame, &row, &mut aligned)?;
        let mut feature = Mat::default();
        self.model.feature(&aligned, &mut feature)?;
        // Copy now: OpenCV reuses this buffer on the next call.
        Ok(feature.data_typed::<f32>()?.to_vec())
    }
}

/// Cosine similarity: 1.0 is identical. Bad input scores lowest (fail closed).
pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return -1.0;
    }
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let norm_a: f32 = a.iter().map(|x| x * x).sum::<f32>().sqrt();
    let norm_b: f32 = b.iter().map(|x| x * x).sum::<f32>().sqrt();
    let score = dot / (norm_a * norm_b);
    if score.is_finite() {
        score
    } else {
        -1.0
    }
}

pub fn verify_demo() -> opencv::Result<()> {
    if !enrollment::template_path().is_file() {
        println!("No enrollment found. Run: rustface enroll");
        return Ok(());
    }
    let saved = enrollment::load_embeddings()?;

    let mut detector = detector::FaceDetector::new()?;
    let mut recognizer = FaceRecognizer::new()?;
    let mut camera = camera::open_camera()?;
    let window = "RustFace - Verification Demo (ESC cancels)";
    highgui::named_window(window, highgui::WINDOW_AUTOSIZE)?;
    println!("Experimental test only. This cannot unlock your laptop.");

    let deadline = Instant::now() + Duration::from_secs(10);
    let mut scores: Vec<f32> = Vec::new();
    let mut several_faces = false;
    while scores.len() < VERIFY_FRAMES && Instant::now() < deadline {
        let frame = camera::read_frame(&mut camera)?;
        let faces = detector.detect(&frame)?;
        highgui::imshow(window, &frame)?;
        if highgui::wait_key(10)? & 0xff == 27 {
            break;
        }
        if faces.len() > 1 {
            several_faces = true;
            break;
        }
        if let Some(face) = faces.first() {
            let live = recognizer.embed(&frame, face)?;
            let best = saved.iter().map(|s| cosine(s, &live)).fold(-1.0, f32::max);
            scores.push(best);
        }
    }

    camera.release()?;
    highgui::destroy_all_windows()?;

    if several_faces {
        println!("NO MATCH: more than one face in view.");
    } else if scores.len() < VERIFY_FRAMES {
        println!("NO MATCH: cancelled, or not enough frames with a face.");
    } else {
        scores.sort_by(f32::total_cmp);
        let median = scores[scores.len() / 2];
        println!(
            "Similarity: lowest {:.3}, median {:.3}, highest {:.3} (threshold {THRESHOLD})",
            scores[0],
            median,
            scores[scores.len() - 1]
        );
        println!("{}", if median >= THRESHOLD { "MATCH" } else { "NO MATCH" });
    }
    Ok(())
}
