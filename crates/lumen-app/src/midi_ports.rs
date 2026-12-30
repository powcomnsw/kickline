//! Which MIDI inputs the computer has. (Real ones, and those made up by a program.)

pub fn list() -> Vec<String> {
    let Ok(input) = midir::MidiInput::new("Kickline scan") else { return Vec::new() };
    input.ports().iter().filter_map(|p| input.port_name(p).ok()).collect()
}
