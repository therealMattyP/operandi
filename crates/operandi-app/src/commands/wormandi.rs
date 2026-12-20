//! A private command-entry gesture (UI only, UIC-225). No command registry,
//! script, history, undo or document state. Only the session best survives Esc.
mod game;
mod paint;

use eframe::egui::{self, Context, Key, TextureHandle, vec2};
use game::{Controls, Game, Phase};

#[derive(Default)]
pub(crate) struct Arcade {
    session: Option<Box<Session>>,
    best: u32,
}
struct Session {
    game: Game,
    logo: Option<TextureHandle>,
    target: Option<f32>,
}
impl Arcade {
    pub fn active(&self) -> bool {
        self.session.is_some()
    }
    pub fn launch(&mut self, line: &str) -> bool {
        if line != "operandi.iloveworms" {
            return false;
        }
        self.session = Some(Box::new(Session {
            game: Game::new(),
            logo: None,
            target: None,
        }));
        true
    }
    pub fn show(&mut self, ctx: &Context) {
        let Some(session) = self.session.as_mut() else {
            return;
        };
        let mut close = ctx.input(|i| i.key_pressed(Key::Escape));
        let screen = ctx.content_rect().size() - vec2(24., 24.);
        let scale = (screen.x / 600.).min(screen.y / 720.).clamp(0.1, 1.);
        crate::window_layout::dialog_place::modal(ctx, egui::Id::new("wormandi"))
            .backdrop_color(egui::Color32::from_black_alpha(190))
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| {
                let (rect, response) =
                    ui.allocate_exact_size(vec2(600., 720.) * scale, egui::Sense::click_and_drag());
                let board = paint::Canvas::new(ui.painter_at(rect), rect.min, scale);
                let exit = board.close_rect();
                let on_exit = response.hover_pos().is_some_and(|p| exit.contains(p));
                close |= on_exit && response.clicked();
                if on_exit || (response.hovered() && session.game.phase != Phase::Playing) {
                    ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                session.input(ctx, &board, &response, on_exit);
                self.best = self.best.max(session.game.score);
                if session.game.phase == Phase::Splash && session.logo.is_none() {
                    session.logo = load_logo(ctx);
                }
                board.draw(&session.game, self.best, session.logo.as_ref(), on_exit);
            });
        // Raw viewport shortcuts also inspect events. The modal owns these keys,
        // including Escape on the frame it disappears.
        ctx.input_mut(|i| {
            i.events
                .retain(|e| !matches!(e, egui::Event::Key { .. } | egui::Event::Text(_)))
        });
        if close {
            self.session = None;
            ctx.request_repaint();
        }
    }
}
impl Session {
    fn input(
        &mut self,
        ctx: &Context,
        board: &paint::Canvas,
        response: &egui::Response,
        on_exit: bool,
    ) {
        let g = &mut self.game;
        let (focused, space, pause, movement, dt) = ctx.input(|i| {
            // Held fire must not restart the game, and holding P pauses only once.
            let tapped = |wanted| {
                i.events.iter().any(|event| {
                    matches!(event, egui::Event::Key {
                        key, pressed: true, repeat: false, ..
                    } if *key == wanted)
                })
            };
            let held = |a, b| i.key_down(a) || i.key_down(b);
            (
                i.focused,
                tapped(Key::Space),
                tapped(Key::P),
                (held(Key::ArrowRight, Key::D) as i8 - held(Key::ArrowLeft, Key::A) as i8) as f32,
                i.unstable_dt,
            )
        });
        if !focused && g.phase == Phase::Playing {
            g.toggle();
        } else if focused
            && (if g.phase == Phase::Playing {
                pause
            } else {
                space || (pause && g.phase == Phase::Paused) || (response.clicked() && !on_exit)
            })
        {
            g.toggle();
            self.target = None;
        } else if focused && g.phase == Phase::Playing {
            if movement != 0. {
                self.target = None;
            } else if !on_exit
                && let Some(p) = response.interact_pointer_pos().or(response.hover_pos())
                && (response.is_pointer_button_down_on()
                    || ctx.input(|i| i.pointer.delta() != egui::Vec2::ZERO))
            {
                self.target = Some(board.column(p));
            }
            let fire = !on_exit && response.is_pointer_button_down_on()
                || ctx.input(|i| i.key_down(Key::Space));
            g.advance(
                dt,
                &Controls {
                    movement,
                    target: self.target,
                    fire,
                },
            );
        }
        if g.phase == Phase::Playing {
            ctx.request_repaint();
        }
    }
}
fn load_logo(ctx: &Context) -> Option<TextureHandle> {
    let img = image::load_from_memory(include_bytes!("../../assets/worm.png"))
        .ok()?
        .into_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    Some(ctx.load_texture(
        "worm",
        egui::ColorImage::from_rgba_unmultiplied(size, &img),
        egui::TextureOptions::LINEAR,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{box_app, draw, key};
    #[test]
    fn exact_entry_only() {
        let mut arcade = Arcade::default();
        for line in [
            "operandi.iloveworms extra",
            "operandi.iloveworms ",
            "Operandi.iloveworms",
        ] {
            assert!(!arcade.launch(line));
        }
        assert!(!arcade.active());
    }

    #[test]
    fn command_box_to_splash_to_play_and_back_without_an_edit() {
        let mut app = box_app();
        let ctx = Context::default();
        crate::theme::install(&ctx);
        let size = vec2(1440., 900.);
        draw(&mut app, &ctx, size, vec![]);
        let records = app.history.log.records.len();
        let recall = app.history.recall.clone();
        let scene = app.editor.scene.clone();
        ctx.memory_mut(|m| m.request_focus(egui::Id::new("command-entry")));
        draw(
            &mut app,
            &ctx,
            size,
            vec![egui::Event::Text("operandi.iloveworms".into())],
        );
        draw(&mut app, &ctx, size, vec![key(Key::Enter)]);
        draw(&mut app, &ctx, size, vec![]);
        let session = app.arcade.session.as_ref().unwrap();
        assert_eq!(session.game.phase, Phase::Splash);
        assert!(session.logo.is_some());
        draw(&mut app, &ctx, size, vec![key(Key::Space)]);
        assert_eq!(
            app.arcade.session.as_ref().unwrap().game.phase,
            Phase::Playing
        );
        for _ in 0..2 {
            draw(&mut app, &ctx, size, vec![key(Key::P)]);
            assert_eq!(
                app.arcade.session.as_ref().unwrap().game.phase,
                Phase::Paused
            );
        }
        draw(&mut app, &ctx, size, vec![key(Key::Escape)]);
        assert!(!app.arcade.active());
        assert_eq!(app.history.log.records.len(), records);
        assert_eq!(app.history.recall, recall);
        assert_eq!(app.editor.scene, scene);
    }
}
