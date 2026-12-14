fn main() {
    match anyplay_capture::list_devices() {
        Ok(d) => {
            println!("camera permission: {:?}", d.camera_permission);
            println!("audio permission: {:?}", d.audio_permission);
            for c in &d.cameras {
                println!(
                    "camera {:?} ({}), {} modes",
                    c.name,
                    c.unique_id,
                    c.modes.len()
                );
                for m in &c.modes {
                    println!("  {}x{} @ {}", m.width, m.height, m.fps);
                }
            }
            for a in &d.audio_inputs {
                println!("audio {:?} ({})", a.name, a.unique_id);
            }
        }
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    }
}
