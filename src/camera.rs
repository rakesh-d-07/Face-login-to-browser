use opencv::{
    core::{Mat, Point, Scalar},
    highgui, imgproc,
    prelude::*,
    videoio,
};
use std::{
    thread,
    time::{Duration, Instant},
};

use crate::detector;

const FRAME_TIMEOUT: Duration = Duration::from_secs(3);

pub fn open_camera() -> opencv::Result<videoio::VideoCapture> {
    let index = std::env::var("RUSTFACE_CAMERA")
        .ok()
        .and_then(|value| value.parse::<i32>().ok())
        .unwrap_or(0);

    let mut camera = videoio::VideoCapture::new(index, videoio::CAP_DSHOW)?;
    if !camera.is_opened()? {
        return Err(opencv::Error::new(
            opencv::core::StsError,
            format!("Could not open camera {index}. Check Windows camera privacy settings."),
        ));
    }
    camera.set(videoio::CAP_PROP_FRAME_WIDTH, 640.0)?;
    camera.set(videoio::CAP_PROP_FRAME_HEIGHT, 480.0)?;
    Ok(camera)
}

/// Returns the next frame, or an error if the camera keeps failing.
pub fn read_frame(camera: &mut videoio::VideoCapture) -> opencv::Result<Mat> {
    let start = Instant::now();
    loop {
        let mut frame = Mat::default();
        if camera.read(&mut frame)? && !frame.empty() {
            return Ok(frame);
        }
        if start.elapsed() >= FRAME_TIMEOUT {
            return Err(opencv::Error::new(
                opencv::core::StsError,
                "Camera stopped delivering frames.",
            ));
        }
        thread::sleep(Duration::from_millis(30));
    }
}

pub fn preview() -> opencv::Result<()> {
    let mut detector = detector::FaceDetector::new()?;
    let mut camera = open_camera()?;
    println!("Camera active. Press ESC or Q in the preview window to exit.");
    let window = "RustFace - Preview (ESC/Q to exit)";
    highgui::named_window(window, highgui::WINDOW_AUTOSIZE)?;
    let green = Scalar::new(40.0, 220.0, 40.0, 0.0);
    let yellow = Scalar::new(0.0, 220.0, 255.0, 0.0);

    loop {
        let mut frame = read_frame(&mut camera)?;
        let faces = detector.detect(&frame)?;

        for face in &faces {
            imgproc::rectangle(&mut frame, face.rect, green, 2, imgproc::LINE_8, 0)?;
            for point in face.landmarks {
                let centre = Point::new(point.x as i32, point.y as i32);
                imgproc::circle(&mut frame, centre, 3, yellow, -1, imgproc::LINE_8, 0)?;
            }
            imgproc::put_text(
                &mut frame,
                &format!("{:.2}", face.score),
                Point::new(face.rect.x, (face.rect.y - 6).max(12)),
                imgproc::FONT_HERSHEY_SIMPLEX,
                0.5,
                green,
                1,
                imgproc::LINE_8,
                false,
            )?;
        }
        imgproc::put_text(
            &mut frame,
            &format!("Faces: {}", faces.len()),
            Point::new(10, 25),
            imgproc::FONT_HERSHEY_SIMPLEX,
            0.7,
            green,
            2,
            imgproc::LINE_8,
            false,
        )?;

        highgui::imshow(window, &frame)?;
        let key = highgui::wait_key(10)? & 0xff;
        if key == 27 || key == b'q' as i32 || key == b'Q' as i32 {
            break;
        }
    }

    camera.release()?;
    highgui::destroy_all_windows()?;
    println!("Camera released.");
    Ok(())
}
