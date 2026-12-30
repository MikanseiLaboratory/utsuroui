//! `RenderCfg::clear_color`: opt-in band clear before `App::paint`.

use utsuroui::app::App;
use utsuroui::band::{MemorySink, read_px};
use utsuroui::color::{BLACK, WHITE, YELLOW};
use utsuroui::dirty::{Dirty, DirtyList};
use utsuroui::event::Event;
use utsuroui::flush::{RenderCfg, flush};
use utsuroui::geom::Rect;
use utsuroui::paint::PaintCx;

const W: u16 = 64;
const H: u16 = 32;
const SCREEN: Rect = Rect::new(0, 0, W, H);
const BAND: u16 = 8;
const BAND_LEN: usize = W as usize * BAND as usize * 2;

/// Paints a single white pixel and deliberately leaves the rest of the band
/// untouched, like a screen transition that forgot to clear its background.
struct OnePixelApp;

impl App for OnePixelApp {
    fn event(&mut self, _event: &Event, _now_us: u64, _dirty: &mut DirtyList) {}

    fn tick(&mut self, _now_us: u64, _dirty: &mut DirtyList) -> bool {
        false
    }

    fn paint(&self, cx: &mut PaintCx<'_>, _now_us: u64) {
        cx.fill_rect(Rect::new(5, 5, 1, 1), WHITE);
    }
}

fn run(cfg: &RenderCfg, dirty: &DirtyList) -> Vec<u8> {
    let mut frame = vec![0u8; W as usize * H as usize * 2];
    let mut buffers = utsuroui::BandBuffers::<BAND_LEN>::new();
    let mut sink = MemorySink::new(&mut frame, W);
    pollster::block_on(flush(&OnePixelApp, &mut sink, dirty, 0, &mut buffers, cfg)).unwrap();
    frame
}

fn px(frame: &[u8], x: u16, y: u16) -> utsuroui::color::Rgb565 {
    read_px(frame, (y as usize * W as usize + x as usize) * 2)
}

#[test]
fn default_leaves_the_band_untouched() {
    let mut dirty = Dirty::new(SCREEN);
    dirty.mark_full();
    let frame = run(&RenderCfg::new(SCREEN, BAND), &dirty);
    assert_eq!(px(&frame, 0, 0), BLACK);
    assert_eq!(px(&frame, 63, 31), BLACK);
    assert_eq!(px(&frame, 5, 5), WHITE);
    // Without a clear colour the band buffer is reused as-is; the painter is
    // responsible for covering it. Only the pixel it drew is guaranteed.
    assert_eq!(px(&frame, 6, 5), BLACK);
}

#[test]
fn clear_color_fills_every_band_before_painting() {
    let mut dirty = Dirty::new(SCREEN);
    dirty.mark_full();
    let cfg = RenderCfg::new(SCREEN, BAND).with_clear_color(YELLOW);
    assert_eq!(cfg.clear_color, Some(YELLOW));
    let frame = run(&cfg, &dirty);
    for y in 0..H {
        for x in 0..W {
            let want = if (x, y) == (5, 5) { WHITE } else { YELLOW };
            assert_eq!(px(&frame, x, y), want, "pixel ({x},{y})");
        }
    }
}

#[test]
fn clear_color_only_touches_dirty_bands() {
    let mut dirty = Dirty::new(SCREEN);
    dirty.add(Rect::new(4, 4, 8, 8));
    let cfg = RenderCfg::new(SCREEN, BAND).with_clear_color(YELLOW);
    let frame = run(&cfg, &dirty);
    // The dirty rectangle is cleared, then the white pixel is painted.
    assert_eq!(px(&frame, 4, 4), YELLOW);
    assert_eq!(px(&frame, 11, 11), YELLOW);
    assert_eq!(px(&frame, 5, 5), WHITE);
    // Outside the dirty rectangle the frame buffer is never written.
    assert_eq!(px(&frame, 3, 4), BLACK);
    assert_eq!(px(&frame, 12, 4), BLACK);
    assert_eq!(px(&frame, 4, 12), BLACK);
}

#[test]
fn clear_color_survives_a_crossfade() {
    struct FadeApp;
    impl App for FadeApp {
        fn event(&mut self, _event: &Event, _now_us: u64, _dirty: &mut DirtyList) {}
        fn tick(&mut self, _now_us: u64, _dirty: &mut DirtyList) -> bool {
            false
        }
        fn paint(&self, cx: &mut PaintCx<'_>, _now_us: u64) {
            cx.fill_rect(Rect::new(0, 0, 2, 2), WHITE);
        }
        fn paint_under(&self, _cx: &mut PaintCx<'_>, _now_us: u64) -> bool {
            false
        }
        fn crossfade_alpha(&self, _now_us: u64) -> Option<u8> {
            Some(0)
        }
    }

    let mut dirty = Dirty::new(SCREEN);
    dirty.mark_full();
    let cfg = RenderCfg::new(SCREEN, BAND).with_clear_color(YELLOW);
    let mut frame = vec![0u8; W as usize * H as usize * 2];
    let mut buffers = utsuroui::BandBuffers::<BAND_LEN>::new();
    let mut sink = MemorySink::new(&mut frame, W);
    pollster::block_on(flush(&FadeApp, &mut sink, &dirty, 0, &mut buffers, &cfg)).unwrap();
    // alpha == 0 shows the under layer, which was cleared to the clear colour
    // because `paint_under` returned false.
    assert_eq!(px(&frame, 0, 0), YELLOW);
    assert_eq!(px(&frame, 40, 20), YELLOW);
}

#[test]
fn a_clear_color_does_not_change_none_behaviour() {
    let mut dirty = Dirty::new(SCREEN);
    dirty.mark_full();
    let plain = RenderCfg::new(SCREEN, BAND);
    let explicit_none = RenderCfg {
        clear_color: None,
        ..plain
    };
    assert_eq!(run(&plain, &dirty), run(&explicit_none, &dirty));
}

#[cfg(feature = "full-fb")]
#[test]
fn full_frame_path_honours_clear_color() {
    use utsuroui::flush::render_full;

    let cfg = RenderCfg::new(SCREEN, BAND).with_clear_color(YELLOW);
    let mut frame = vec![0u8; W as usize * H as usize * 2];
    render_full(&OnePixelApp, &mut frame, &cfg, 0);
    for y in 0..H {
        for x in 0..W {
            let want = if (x, y) == (5, 5) { WHITE } else { YELLOW };
            assert_eq!(px(&frame, x, y), want, "pixel ({x},{y})");
        }
    }
}
