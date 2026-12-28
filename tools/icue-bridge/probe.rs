//! Runs the same FreeRGB transport without hardware access or elevation.
#[path = "../../src/stream_deck.rs"]
mod stream_deck;
fn main() {
    let _bridge = stream_deck::start(true).expect("FreeRGB Stream Deck bridge");
    println!("FreeRGB: teclado de teste G1-G6 anunciado; nenhum evento de tecla é gerado.");
    loop {
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}
