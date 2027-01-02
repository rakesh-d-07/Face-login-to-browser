//! Face detection with OpenCV's YuNet model.
//! Detection only finds faces; it does not identify anyone.

use opencv::{
    core::{Mat, Point2f, Ptr, Rect, Size},
    imgproc,
    objdetect::FaceDetectorYN,
    prelude::*,
};
use std::path::PathBuf;

const MODEL_FILE: &str = "face_detection_yunet_2023mar.onnx";
const SCORE_THRESHOLD: f32 = 0.9;
const NMS_THRESHOLD: f32 = 0.3;
const TOP_K: i32 = 5000;

pub struct Face {
    /// Bounding box, clipped to the frame.
    pub rect: Rect,
    /// Right eye, left eye, nose tip, right mouth corner, left mouth corner
    /// ("right" and "left" are the person's own).
    pub landmarks: [Point2f; 5],
    pub score: f32,
}

pub struct FaceDetector {
    model: Ptr<FaceDetectorYN>,
}

fn model_path() -> PathBuf {
    crate::app_dir().join("models").join(MODEL_FILE)
}

fn error(message: String) -> opencv::Error {
    opencv::Error::new(opencv::core::StsError, message)
}

impl FaceDetector {
    /// Loads the model once; reuse the detector for every frame.
    pub fn new() -> opencv::Result<Self> {
        let path = model_path();
        if !path.is_file() {
            return Err(error(format!("YuNet model not found: {}", path.display())));
        }
        let path = path
            .to_str()
            .ok_or_else(|| error("Model path is not valid UTF-8".to_string()))?;
        let model = FaceDetectorYN::create(
            path,
            "",
            Size::new(320, 320),
            SCORE_THRESHOLD,
            NMS_THRESHOLD,
            TOP_K,
            0, // default backend
            0, // CPU
        )?;
        Ok(Self { model })
    }

    pub fn detect(&mut self, frame: &Mat) -> opencv::Result<Vec<Face>> {
        let size = frame.size()?;
        self.model.set_input_size(size)?;

        // One row per face: x, y, w, h, five (x, y) landmarks, score.
        let mut rows = Mat::default();
        self.model.detect(frame, &mut rows)?;

        let mut faces = Vec::new();
        for r in 0..rows.rows() {
            let value = |c: i32| -> opencv::Result<f32> { Ok(*rows.at_2d::<f32>(r, c)?) };

            let x1 = (value(0)?.round() as i32).clamp(0, size.width);
            let y1 = (value(1)?.round() as i32).clamp(0, size.height);
            let x2 = ((value(0)? + value(2)?).round() as i32).clamp(0, size.width);
            let y2 = ((value(1)? + value(3)?).round() as i32).clamp(0, size.height);
            if x2 <= x1 || y2 <= y1 {
                continue;
            }

            let mut landmarks = [Point2f::default(); 5];
            for (i, point) in landmarks.iter_mut().enumerate() {
                let c = 4 + 2 * i as i32;
                *point = Point2f::new(value(c)?, value(c + 1)?);
            }

            faces.push(Face {
                rect: Rect::new(x1, y1, x2 - x1, y2 - y1),
                landmarks,
                score: value(14)?,
            });
        }
        Ok(faces)
    }
}

/// Used only by the insecure pixel-comparison demo.
pub fn grayscale_face(frame: &Mat, rect: Rect) -> opencv::Result<Mat> {
    let face = Mat::roi(frame, rect)?;
    let mut gray = Mat::default();
    imgproc::cvt_color(&face, &mut gray, imgproc::COLOR_BGR2GRAY, 0)?;
    let mut normalized = Mat::default();
    imgproc::resize(
        &gray,
        &mut normalized,
        Size::new(100, 100),
        0.0,
        0.0,
        imgproc::INTER_AREA,
    )?;
    Ok(normalized)
}
