use std::time::Duration;

use ironrdp_connector::connection_activation::{
    ConnectionActivationFactory, ConnectionActivationState,
};
use ironrdp_connector::{ConnectionResult, DesktopSize, Sequence};
use ironrdp_core::WriteBuf;
use ironrdp_graphics::image_processing::PixelFormat;
use ironrdp_pdu::rdp::capability_sets::InputFlags;
use ironrdp_session::image::DecodedImage;
use ironrdp_session::{ActiveStage, ActiveStageBuilder, ActiveStageOutput as Output};
use ironrdp_tokio::{FramedWrite, single_sequence_step};
use tokio::io::AsyncWriteExt;
use tokio::sync::{Notify, mpsc};
use tokio::time::{Instant, sleep_until, timeout};

use crate::{Callback, Event, Failure, Transport, input};

const FRAME_INTERVAL: Duration = Duration::from_micros(33_333);
const INVALID_FRAME: &str = "The remote desktop sent an invalid update.";
const CLOSED: &str = "The network connection closed unexpectedly.";

// Always validate the server's negotiated dimensions before allocating.
// A 4K session needs about 32 MiB for each complete RGBA framebuffer.
pub(super) fn valid_size(size: DesktopSize) -> bool {
    (1..=8192).contains(&size.width)
        && (1..=8192).contains(&size.height)
        && u32::from(size.width) * u32::from(size.height) <= 4096 * 2304
}

fn canvas(size: DesktopSize) -> Result<DecodedImage, Failure> {
    if !valid_size(size) {
        return Err("The remote display size is outside the supported range.".into());
    }
    Ok(DecodedImage::new(
        PixelFormat::RgbA32,
        size.width,
        size.height,
    ))
}

struct Desktop {
    image: DecodedImage,
    stage: ActiveStage,
    activation: ConnectionActivationFactory,
    input_flags: InputFlags,
    refresh: bool,
    suppress: bool,
}

impl Desktop {
    fn new(result: ConnectionResult) -> Result<Self, Failure> {
        let stage = ActiveStageBuilder {
            static_channels: result.static_channels,
            user_channel_id: result.user_channel_id,
            io_channel_id: result.io_channel_id,
            message_channel_id: result.message_channel_id,
            share_id: result.share_id,
            compression_type: result.compression_type,
            enable_server_pointer: result.enable_server_pointer,
            pointer_software_rendering: result.pointer_software_rendering,
        }
        .build();
        Ok(Self {
            image: canvas(result.desktop_size)?,
            stage,
            // The connector's factory clones the sign-in credentials. Display
            // reactivation needs only capabilities and channel identifiers.
            activation: ConnectionActivationFactory::new(
                crate::settings(
                    result.desktop_size,
                    String::new(),
                    String::new(),
                    String::new(),
                ),
                result.io_channel_id,
                result.user_channel_id,
            ),
            input_flags: result.input_flags,
            refresh: result.refresh_rect_support,
            suppress: result.suppress_output_support,
        })
    }

    async fn reactivate(&mut self, stream: &mut Transport) -> Result<(), Failure> {
        let mut sequence = self.activation.create();
        let mut buf = WriteBuf::new();
        while !sequence.state().is_terminal() {
            single_sequence_step(stream, &mut sequence, &mut buf)
                .await
                .map_err(|_| "The server could not resume the desktop.")?;
        }
        let ConnectionActivationState::Finalized {
            desktop_size,
            share_id,
            input_flags,
            static_channel_chunk_size,
            enable_server_pointer,
            pointer_software_rendering,
            refresh_rect_support,
            suppress_output_support,
            ..
        } = sequence.connection_activation_state()
        else {
            return Err("The remote desktop could not be reactivated.".into());
        };
        if !self.stage.reactivate(
            sequence.io_channel_id(),
            sequence.user_channel_id(),
            share_id,
            enable_server_pointer,
            pointer_software_rendering,
            static_channel_chunk_size,
        ) {
            return Err(INVALID_FRAME.into());
        }
        self.image = canvas(desktop_size)?;
        self.input_flags = input_flags;
        self.refresh = refresh_rect_support;
        self.suppress = suppress_output_support;
        Ok(())
    }

    async fn pump(
        &mut self,
        stream: &mut Transport,
        mut input: mpsc::Receiver<input::Input>,
        callback: &mut Callback,
    ) -> Result<(), Failure> {
        let mut batch = Vec::with_capacity(64);
        let mut dirty = false;
        let mut next = Instant::now();
        callback(Event::Status("Connected".into()));
        loop {
            tokio::select! {
                // Coalesce bitmap tiles. A static desktop schedules no wakeups.
                _ = sleep_until(next), if dirty => {
                    callback(Event::Frame {
                        width: self.image.width(),
                        height: self.image.height(),
                        rgba: self.image.data().to_vec(),
                    });
                    dirty = false;
                    next = Instant::now() + FRAME_INTERVAL;
                }
                n = input.recv_many(&mut batch, 64) => {
                    if n == 0 { return Ok(()); }
                    let frames = input::encode(&self.stage, self.input_flags, &mut batch)
                        .map_err(|_| "Could not encode remote input.")?;
                    write_frames(stream, frames).await?;
                }
                packet = stream.read_pdu() => {
                    let (action, bytes) = packet.map_err(|_| CLOSED)?;
                    let outputs = self.stage.process(&mut self.image, action, &bytes, stream.last_read_at())
                        .map_err(|_| INVALID_FRAME)?;
                    for output in outputs {
                        match output {
                            Output::ResponseFrame(data) => stream.write_all(&data).await.map_err(|_| CLOSED)?,
                            Output::GraphicsUpdate(_) => dirty = true,
                            Output::Terminate(_) => return Ok(()),
                            Output::DeactivateAll => {
                                dirty = false;
                                timeout(Duration::from_secs(30), self.reactivate(stream))
                                    .await.map_err(|_| "Resuming the desktop timed out.")??;
                            }
                            _ => {}
                        }
                    }
                    if self.stage.take_bitmap_recovery_request() {
                        let frames = self.stage.request_full_redraw(
                            self.image.width(), self.image.height(), self.refresh, self.suppress,
                        ).map_err(|_| INVALID_FRAME)?;
                        write_frames(stream, frames).await?;
                    }
                }
            }
        }
    }

    async fn shutdown(&mut self, stream: &mut Transport) -> Option<()> {
        for output in self.stage.graceful_shutdown().ok()? {
            if let Output::ResponseFrame(data) = output {
                stream.write_all(&data).await.ok()?;
            }
        }
        loop {
            let (action, bytes) = stream.read_pdu().await.ok()?;
            let replies = self
                .stage
                .process(&mut self.image, action, &bytes, stream.last_read_at())
                .ok()?;
            for reply in replies {
                match reply {
                    Output::Terminate(_) => return Some(()),
                    Output::ResponseFrame(data) => stream.write_all(&data).await.ok()?,
                    _ => {}
                }
            }
        }
    }
}

async fn write_frames(stream: &mut Transport, frames: Vec<Vec<u8>>) -> Result<(), Failure> {
    for frame in frames {
        stream.write_all(&frame).await.map_err(|_| CLOSED)?;
    }
    Ok(())
}

pub(super) async fn drive(
    result: ConnectionResult,
    mut stream: Transport,
    input: mpsc::Receiver<input::Input>,
    callback: &mut Callback,
    stop: &Notify,
) -> Result<(), Failure> {
    let mut desktop = Desktop::new(result)?;
    let result = tokio::select! {
        biased;
        _ = stop.notified() => {
            let _ = timeout(Duration::from_millis(500), desktop.shutdown(&mut stream)).await;
            Ok(())
        }
        result = desktop.pump(&mut stream, input, callback) => result,
    };
    let _ = timeout(
        Duration::from_millis(100),
        stream.get_inner_mut().0.shutdown(),
    )
    .await;
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn framebuffer_allocations_are_bounded() {
        let size = |width, height| DesktopSize { width, height };
        assert!(valid_size(size(3840, 2160)));
        assert!(!valid_size(size(0, 1)));
        assert!(!valid_size(size(8192, 8192)));
        assert!(!valid_size(size(u16::MAX, u16::MAX)));
    }
}
