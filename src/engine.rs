//! Face detection (YuNet), recognition (SFace) and a blink check.
//! Experimental: the blink check stops a still photo at best, not a video replay.
use opencv::{
    core::{self, Mat, Point, Point2f, Ptr, Rect, Scalar, Size, Vector},
    highgui, imgcodecs, imgproc,
    objdetect::{CascadeClassifier, FaceDetectorYN, FaceRecognizerSF},
    prelude::*,
    videoio,
};
use std::{
    fs,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};

pub const DETECT_MODEL: &str = "face_detection_yunet_2023mar.onnx";
pub const RECOGNIZE_MODEL: &str = "face_recognition_sface_2021dec.onnx";
pub const EYE_CASCADE: &str = "haarcascade_eye_tree_eyeglasses.xml";
/// Cosine threshold from OpenCV's SFace sample. Not calibrated for your camera.
const THRESHOLD: f32 = 0.363;
const SAMPLES: usize = 10;

type Res<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

pub struct Face {
    rect: Rect,
    landmarks: [Point2f; 5],
    score: f32,
}

pub struct Engine {
    detector: Ptr<FaceDetectorYN>,
    recognizer: Ptr<FaceRecognizerSF>,
    eyes: CascadeClassifier,
}

pub fn template_path() -> PathBuf {
    crate::data_dir().join("embeddings.txt")
}

fn need(path: PathBuf) -> Res<String> {
    if !path.is_file() {
        return Err(format!("Missing file: {}", path.display()).into());
    }
    Ok(path.to_str().ok_or("Path is not valid text")?.to_string())
}

/// One face per line. Any damaged line rejects the whole file.
fn parse_templates(text: &str) -> Res<Vec<Vec<f32>>> {
    let mut all = Vec::new();
    for line in text.lines() {
        let values: Vec<f32> = line.split_whitespace().map(str::parse).collect::<Result<_, _>>()?;
        if values.len() != 128 || values.iter().any(|v| !v.is_finite()) {
            return Err("Enrollment file is damaged. Run: rustface enroll".into());
        }
        all.push(values);
    }
    if all.is_empty() {
        return Err("Enrollment file is empty. Run: rustface enroll".into());
    }
    Ok(all)
}

/// 1.0 is identical. Bad input scores lowest (fail closed).
fn cosine(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() || a.is_empty() {
        return -1.0;
    }
    let dot: f32 = a.iter().zip(b).map(|(x, y)| x * y).sum();
    let norm = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>().sqrt();
    let score = dot / (norm(a) * norm(b));
    if score.is_finite() { score } else { -1.0 }
}

#[derive(Clone, Copy, PartialEq)]
enum Eyes {
    Open,
    Closed,
    Unsure,
}

/// Open for several frames, closed briefly, then open again.
#[derive(Default)]
struct Blink {
    open_before: u32,
    closed_since: Option<Instant>,
    open_after: u32,
}

impl Blink {
    fn update(&mut self, eyes: Eyes, now: Instant) -> bool {
        if let Some(start) = self.closed_since {
            if self.open_after == 0 && now.duration_since(start) > Duration::from_millis(700) {
                *self = Self::default();
                return false;
            }
        }
        match eyes {
            Eyes::Open if self.closed_since.is_some() => self.open_after += 1,
            Eyes::Open => self.open_before += 1,
            Eyes::Closed if self.open_before >= 3 => {
                self.closed_since.get_or_insert(now);
                self.open_after = 0;
            }
            Eyes::Closed => self.open_before = 0,
            Eyes::Unsure => {}
        }
        self.open_after >= 2
    }
}

struct Camera(videoio::VideoCapture);

impl Camera {
    fn open() -> Res<Self> {
        let api = if cfg!(windows) { videoio::CAP_DSHOW } else { videoio::CAP_ANY };
        let mut cap = videoio::VideoCapture::new(0, api)?;
        if !cap.is_opened()? {
            return Err("Could not open the camera. Close other camera apps and check Windows camera privacy.".into());
        }
        cap.set(videoio::CAP_PROP_FRAME_WIDTH, 640.0)?;
        cap.set(videoio::CAP_PROP_FRAME_HEIGHT, 480.0)?;
        Ok(Self(cap))
    }

    fn read(&mut self) -> Res<Mat> {
        let start = Instant::now();
        loop {
            let mut frame = Mat::default();
            if self.0.read(&mut frame)? && !frame.empty() {
                return Ok(frame);
            }
            if start.elapsed() > Duration::from_secs(3) {
                return Err("Camera stopped delivering frames.".into());
            }
            thread::sleep(Duration::from_millis(30));
        }
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        let _ = self.0.release(); // released on every path, including errors
    }
}

fn label(frame: &mut Mat, text: &str) -> opencv::Result<()> {
    imgproc::put_text(
        frame,
        text,
        Point::new(10, 30),
        imgproc::FONT_HERSHEY_SIMPLEX,
        0.8,
        Scalar::new(40.0, 220.0, 40.0, 0.0),
        2,
        imgproc::LINE_8,
        false,
    )
}

fn mirrored_jpeg(frame: &Mat, status: &str) -> opencv::Result<Vec<u8>> {
    let mut mirrored = Mat::default();
    core::flip(frame, &mut mirrored, 1)?;
    label(&mut mirrored, status)?;
    let mut jpeg = Vector::<u8>::new();
    imgcodecs::imencode(".jpg", &mirrored, &mut jpeg, &Vector::new())?;
    Ok(jpeg.to_vec())
}

impl Engine {
    /// Loads the models once. Files are expected beside the program.
    pub fn load() -> Res<Self> {
        let dir = crate::app_dir();
        let detector = need(dir.join("models").join(DETECT_MODEL))?;
        let recognizer = need(dir.join("models").join(RECOGNIZE_MODEL))?;
        let cascade = need(dir.join(EYE_CASCADE))?;
        let eyes = CascadeClassifier::new(&cascade)?;
        if eyes.empty()? {
            return Err("Eye detector could not be loaded.".into());
        }
        Ok(Self {
            detector: FaceDetectorYN::create(&detector, "", Size::new(320, 320), 0.9, 0.3, 5000, 0, 0)?,
            recognizer: FaceRecognizerSF::create(&recognizer, "", 0, 0)?,
            eyes,
        })
    }

    fn detect(&mut self, frame: &Mat) -> Res<Vec<Face>> {
        let size = frame.size()?;
        self.detector.set_input_size(size)?;
        let mut rows = Mat::default();
        self.detector.detect(frame, &mut rows)?;
        let mut faces = Vec::new();
        for r in 0..rows.rows() {
            let v = |c: i32| -> opencv::Result<f32> { Ok(*rows.at_2d::<f32>(r, c)?) };
            let x1 = (v(0)?.round() as i32).clamp(0, size.width);
            let y1 = (v(1)?.round() as i32).clamp(0, size.height);
            let x2 = ((v(0)? + v(2)?).round() as i32).clamp(0, size.width);
            let y2 = ((v(1)? + v(3)?).round() as i32).clamp(0, size.height);
            if x2 <= x1 || y2 <= y1 {
                continue;
            }
            let mut landmarks = [Point2f::default(); 5];
            for (i, p) in landmarks.iter_mut().enumerate() {
                *p = Point2f::new(v(4 + 2 * i as i32)?, v(5 + 2 * i as i32)?);
            }
            faces.push(Face { rect: Rect::new(x1, y1, x2 - x1, y2 - y1), landmarks, score: v(14)? });
        }
        Ok(faces)
    }

    fn embed(&mut self, frame: &Mat, face: &Face) -> Res<Vec<f32>> {
        let mut row = [0f32; 15];
        row[0] = face.rect.x as f32;
        row[1] = face.rect.y as f32;
        row[2] = face.rect.width as f32;
        row[3] = face.rect.height as f32;
        for (i, p) in face.landmarks.iter().enumerate() {
            row[4 + 2 * i] = p.x;
            row[5 + 2 * i] = p.y;
        }
        row[14] = face.score;
        let row = Mat::from_slice_2d(&[row])?;
        let mut aligned = Mat::default();
        self.recognizer.align_crop(frame, &row, &mut aligned)?;
        let mut feature = Mat::default();
        self.recognizer.feature(&aligned, &mut feature)?;
        Ok(feature.data_typed::<f32>()?.to_vec())
    }

    fn eye_open(&mut self, gray: &Mat, centre: Point2f, face_width: i32) -> Res<bool> {
        let side = (face_width as f32 * 0.35) as i32;
        let x = (centre.x as i32 - side / 2).max(0);
        let y = (centre.y as i32 - side / 2).max(0);
        let (w, h) = (side.min(gray.cols() - x), side.min(gray.rows() - y));
        if w < 24 || h < 24 {
            return Ok(false);
        }
        let region = Mat::roi(gray, Rect::new(x, y, w, h))?;
        let mut even = Mat::default();
        imgproc::equalize_hist(&region, &mut even)?;
        let mut found = Vector::<Rect>::new();
        self.eyes.detect_multi_scale(&even, &mut found, 1.05, 3, 0, Size::new(side / 4, side / 4), Size::default())?;
        Ok(!found.is_empty())
    }

    pub fn enroll(&mut self) -> Res<()> {
        println!("Only you should be in view. Turn your head a little between samples. ESC cancels.");
        let mut camera = Camera::open()?;
        let window = "RustFace enrollment";
        highgui::named_window(window, highgui::WINDOW_AUTOSIZE)?;
        let mut samples: Vec<Vec<f32>> = Vec::new();
        let mut last = Instant::now();
        let deadline = Instant::now() + Duration::from_secs(30);
        while samples.len() < SAMPLES && Instant::now() < deadline {
            let mut frame = camera.read()?;
            let faces = self.detect(&frame)?;
            if faces.len() == 1 && last.elapsed() >= Duration::from_millis(800) {
                samples.push(self.embed(&frame, &faces[0])?);
                last = Instant::now();
                println!("Sample {}/{SAMPLES}", samples.len());
            }
            label(&mut frame, &format!("Samples {}/{SAMPLES}  Faces {}", samples.len(), faces.len()))?;
            highgui::imshow(window, &frame)?;
            if highgui::wait_key(10)? & 0xff == 27 {
                break;
            }
        }
        drop(camera);
        highgui::destroy_all_windows()?;
        if samples.len() < SAMPLES {
            return Err("Enrollment not saved: not enough samples.".into());
        }
        let text: String = samples
            .iter()
            .map(|s| s.iter().map(f32::to_string).collect::<Vec<_>>().join(" ") + "\n")
            .collect();
        fs::create_dir_all(crate::data_dir())?;
        let temp = template_path().with_extension("tmp");
        fs::write(&temp, text)?;
        fs::rename(&temp, template_path())?;
        println!("Saved: {}", template_path().display());
        Ok(())
    }

    /// Ok(true) only for your face plus a blink. `frame_out` gets each preview
    /// picture; returning false from it cancels.
    pub fn verify(&mut self, mut frame_out: impl FnMut(Vec<u8>, &str) -> bool) -> Res<bool> {
        let saved = parse_templates(&fs::read_to_string(template_path()).map_err(|_| "No face enrolled. Run: rustface enroll")?)?;
        let mut camera = Camera::open()?;
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut blink = Blink::default();
        let mut open_frames = 0u32;
        let mut last_nose: Option<Point2f> = None;

        while Instant::now() < deadline {
            let frame = camera.read()?;
            let faces = self.detect(&frame)?;
            let mut status = "Show one face";
            if faces.len() == 1 {
                let face = &faces[0];
                let nose = face.landmarks[2];
                let moved = last_nose.is_some_and(|l| (nose.x - l.x).hypot(nose.y - l.y) > 0.08 * face.rect.width as f32);
                last_nose = Some(nose);
                let mut gray = Mat::default();
                imgproc::cvt_color(&frame, &mut gray, imgproc::COLOR_BGR2GRAY, 0)?;
                let right = self.eye_open(&gray, face.landmarks[0], face.rect.width)?;
                let left = self.eye_open(&gray, face.landmarks[1], face.rect.width)?;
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
                // Recognition is slow: every 5th open frame, and all after eyes close.
                let check = eyes == Eyes::Open && (open_frames % 5 == 0 || blink.closed_since.is_some());
                if eyes == Eyes::Open {
                    open_frames += 1;
                }
                let stranger = check && {
                    let live = self.embed(&frame, face)?;
                    saved.iter().map(|s| cosine(s, &live)).fold(-1.0, f32::max) < THRESHOLD
                };
                if moved || stranger {
                    blink = Blink::default();
                    open_frames = 0;
                    status = if stranger { "Not recognised" } else { "Hold still" };
                } else if blink.update(eyes, Instant::now()) {
                    return Ok(true);
                }
            } else {
                blink = Blink::default();
                open_frames = 0;
                last_nose = None;
            }
            if !frame_out(mirrored_jpeg(&frame, status)?, status) {
                break;
            }
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needs_a_whole_blink() {
        let t = Instant::now();
        let mut b = Blink::default();
        for e in [Eyes::Open, Eyes::Open, Eyes::Open, Eyes::Closed, Eyes::Open] {
            assert!(!b.update(e, t));
        }
        assert!(b.update(Eyes::Open, t));
        let mut photo = Blink::default();
        assert!((0..50).all(|_| !photo.update(Eyes::Open, t)));
    }

    #[test]
    fn damaged_templates_are_rejected() {
        assert!(parse_templates("").is_err());
        assert!(parse_templates("1 2 3").is_err());
        assert_eq!(cosine(&[0.0], &[0.0]), -1.0);
    }
}
