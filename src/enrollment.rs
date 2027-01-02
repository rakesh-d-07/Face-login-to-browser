use opencv::{
    core::{Point, Scalar},
    highgui, imgproc,
    prelude::*,
};
use std::{
    fs,
    io::Write,
    path::PathBuf,
    time::{Duration, Instant},
};

use crate::{camera, detector, recognizer};

const SAMPLES: usize = 10;
const SAMPLE_GAP: Duration = Duration::from_millis(800);
const EMBEDDING_LEN: usize = 128;

pub fn template_path() -> PathBuf {
    crate::data_dir().join("embeddings.txt")
}

fn error(message: impl Into<String>) -> opencv::Error {
    opencv::Error::new(opencv::core::StsError, message.into())
}

/// One embedding per line. Any damaged line rejects the whole file.
pub fn load_embeddings() -> opencv::Result<Vec<Vec<f32>>> {
    let text = fs::read_to_string(template_path()).map_err(|e| error(e.to_string()))?;
    let mut all = Vec::new();
    for line in text.lines() {
        let values: Vec<f32> = line
            .split_whitespace()
            .map(|v| v.parse::<f32>())
            .collect::<Result<_, _>>()
            .map_err(|_| error("Enrollment file is damaged. Run: rustface enroll"))?;
        if values.len() != EMBEDDING_LEN || values.iter().any(|v| !v.is_finite()) {
            return Err(error("Enrollment file is damaged. Run: rustface enroll"));
        }
        all.push(values);
    }
    if all.is_empty() {
        return Err(error("Enrollment file is empty. Run: rustface enroll"));
    }
    Ok(all)
}

/// Writes a private temporary file, then renames it over the old one.
fn save_embeddings(samples: &[Vec<f32>]) -> std::io::Result<()> {
    let path = template_path();
    let parent = path.parent().expect("template path has a parent");
    fs::create_dir_all(parent)?;

    let temp = path.with_extension("tmp");
    let _ = fs::remove_file(&temp);
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    for sample in samples {
        let line: Vec<String> = sample.iter().map(|v| v.to_string()).collect();
        writeln!(file, "{}", line.join(" "))?;
    }
    file.sync_all()?;
    fs::rename(&temp, &path)
}

pub fn enroll() -> opencv::Result<()> {
    println!("Only you should be in view. Slowly turn your head a little between samples.");

    let mut detector = detector::FaceDetector::new()?;
    let mut recognizer = recognizer::FaceRecognizer::new()?;
    let mut camera = camera::open_camera()?;
    let window = "RustFace - Enrollment (ESC cancels)";
    highgui::named_window(window, highgui::WINDOW_AUTOSIZE)?;

    let mut samples = Vec::new();
    let mut last_sample = Instant::now();
    let deadline = Instant::now() + Duration::from_secs(30);
    while samples.len() < SAMPLES && Instant::now() < deadline {
        let mut frame = camera::read_frame(&mut camera)?;
        let faces = detector.detect(&frame)?;

        if faces.len() == 1 && last_sample.elapsed() >= SAMPLE_GAP {
            samples.push(recognizer.embed(&frame, &faces[0])?);
            last_sample = Instant::now();
            println!("Sample {}/{SAMPLES}", samples.len());
        }

        imgproc::put_text(
            &mut frame,
            &format!("Samples: {}/{SAMPLES}  Faces: {}", samples.len(), faces.len()),
            Point::new(10, 25),
            imgproc::FONT_HERSHEY_SIMPLEX,
            0.7,
            Scalar::new(40.0, 220.0, 40.0, 0.0),
            2,
            imgproc::LINE_8,
            false,
        )?;
        highgui::imshow(window, &frame)?;
        if highgui::wait_key(10)? & 0xff == 27 {
            break;
        }
    }

    camera.release()?;
    highgui::destroy_all_windows()?;

    if samples.len() < SAMPLES {
        println!("Enrollment not saved: only {}/{SAMPLES} samples.", samples.len());
        return Ok(());
    }
    save_embeddings(&samples).map_err(|e| error(e.to_string()))?;
    println!("Enrollment saved: {}", template_path().display());
    Ok(())
}
