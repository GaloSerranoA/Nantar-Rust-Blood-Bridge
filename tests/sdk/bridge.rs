#![deny(unsafe_code)]

use nantar_blood_host::{Alphabet, Encoder};
use nantar_bridge::{Adapter, Engine, Error, Result, export_bridge};

fn open(config: &[u8]) -> Result<Box<dyn Engine>> {
    if !config.is_empty() {
        return Err(Error::config("stream-url takes no configuration"));
    }
    let mut stream = Encoder::new(Alphabet::UrlNoPad)?;
    Ok(Box::new(move |part: &[u8]| {
        if part.is_empty() {
            stream.finish()
        } else {
            stream.update(part)
        }
    }))
}

export_bridge!(&[Adapter {
    name: "stream-url",
    description: "Streaming URL-safe Base64; the empty request finishes the stream",
    open
}]);
