#![cfg(feature = "pipeline")]

//! The GUI app must return to rest after every interaction: a tween that never
//! settles keeps the loop flushing forever, which looks frozen on hardware.

#[path = "../../../examples/gui-showcase/src/style.rs"]
mod style;

#[path = "../../../examples/gui-showcase/src/app.rs"]
mod app;

use utsuroui::app::App;
use utsuroui::band::{BandSink, MemorySink};
use utsuroui::dirty::Dirty;
use utsuroui::event::Event;
use utsuroui::flush::{RenderCfg, flush_pipelined};
use utsuroui::geom::Rect;

const BAND_H: u16 = 16;
const BAND_LEN: usize = style::W as usize * BAND_H as usize * 2;
const FRAME_LEN: usize = style::W as usize * style::H as usize * 2;
const STEP_US: u64 = 16_000;

struct SlowSink<'a> {
    inner: MemorySink<'a>,
}

impl BandSink for SlowSink<'_> {
    type Error = core::convert::Infallible;

    async fn write_band(&mut self, rect: Rect, bytes: &[u8]) -> Result<(), Self::Error> {
        // Two yields: like a DMA transfer that takes a while.
        embassy_futures::yield_now().await;
        embassy_futures::yield_now().await;
        self.inner.write_band(rect, bytes).await
    }
}

#[test]
fn every_interaction_quiesces() {
    let mut app = app::GuiApp::new();
    let mut dirty = Dirty::new(style::SCREEN);
    let mut frame = vec![0u8; FRAME_LEN];
    let cfg = RenderCfg::new(style::SCREEN, BAND_H);
    let mut buffers = utsuroui::BandBuffers::<BAND_LEN>::new();
    let mut now = 0u64;

    let script: &[&[Event]] = &[
        &[Event::Next],
        &[Event::Next, Event::Next],
        &[Event::Previous, Event::Previous],
        &[Event::Next, Event::Next, Event::Next, Event::Next], // wrap around
        &[Event::Select],
        &[Event::Next, Event::Select],
        &[Event::Select, Event::Select],
        &[Event::Back, Event::Next, Event::Next, Event::Select],
        &[
            Event::Select,
            Event::Back,
            Event::Next,
            Event::Next,
            Event::Next,
            Event::Select,
        ],
        &[Event::Select, Event::Back],
        &[Event::Next, Event::Next],
        &[Event::LongPress],
        &[Event::Back],
        &[
            Event::Next,
            Event::Next,
            Event::Next,
            Event::Next,
            Event::Next,
        ],
        &[Event::Select, Event::Select],
        &[Event::Back],
    ];

    for (round, events) in script.iter().enumerate() {
        for event in *events {
            app.event(event, now, &mut dirty);
        }

        // Run frames until the app stops asking for them, with a bound.
        let mut frames = 0;
        loop {
            now += STEP_US;
            let animating = app.tick(now, &mut dirty);
            if !dirty.is_empty() {
                let mut sink = SlowSink {
                    inner: MemorySink::new(&mut frame, style::W),
                };
                pollster::block_on(flush_pipelined(
                    &app,
                    &mut sink,
                    &dirty,
                    now,
                    &mut buffers,
                    &cfg,
                ))
                .expect("flush");
                dirty.clear();
            }
            frames += 1;
            if !animating && dirty.is_empty() {
                break;
            }
            assert!(
                frames < 300,
                "round {round}: never quiesced (animating after {frames} frames)"
            );
        }
    }
}
