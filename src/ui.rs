//! Window layout: menus, ribbon toolbar, shapes panel, format panel, page tabs, dialogs.

use crate::app::*;
use crate::canvas::StencilItem;
use crate::geometry;
use crate::layout::{self, LayoutKind};
use crate::model::*;
use crate::stencils::{self, make_shape, CATEGORIES};
use egui::{Color32, CornerRadius, Pos2, Rect, RichText, Sense, Stroke, Vec2};

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.title()));
        self.handle_close(&ctx);
        self.handle_dropped_files(&ctx);
        self.shortcuts(&ctx);

        egui::Panel::top("menu").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| self.menu_bar(ui));
        });
        egui::Panel::top("ribbon").show(ui, |ui| self.ribbon(ui));
        egui::Panel::bottom("status").show(ui, |ui| self.status_bar(ui));
        egui::Panel::left("shapes").default_size(232.0).size_range(160.0..=420.0).show(ui, |ui| self.shapes_panel(ui));
        egui::Panel::right("format").default_size(270.0).size_range(220.0..=440.0).show(ui, |ui| self.format_panel(ui));
        egui::CentralPanel::default().frame(egui::Frame::NONE).show(ui, |ui| self.canvas(ui));
        self.dialogs(&ctx);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.save_settings(storage);
    }
}

impl App {
    fn handle_close(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && self.dirty && !self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.dlg.confirm_close = true;
        }
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let files = ctx.input(|i| i.raw.dropped_files.clone());
        for f in files {
            let p = f.path().to_path_buf();
            if p.as_os_str().is_empty() {
                continue;
            }
            let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
            match ext.as_str() {
                "vssx" | "vssm" => {
                    let name = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                    match read_limited(&p).and_then(|b| crate::vsdx::import_stencil(b, &name)) {
                        Ok(st) => {
                            self.set_status(format!("Imported {} shapes from {}", st.masters.len(), name));
                            self.user_stencils.retain(|s| s.name != st.name);
                            self.user_stencils.push(st);
                        }
                        Err(e) => self.set_status(e),
                    }
                }
                "png" | "jpg" | "jpeg" | "gif" | "bmp" => {
                    // Reuse the insert path with a known file.
                    if let Ok(bytes) = std::fs::read(&p).map(|b| if b.len() > 50 << 20 { Vec::new() } else { b }) {
                        if let Some(img) = decode_image_limited(&bytes, 20_000) {
                            use base64::Engine;
                            let stored = if bytes.starts_with(&[0x89, b'P']) || bytes.starts_with(&[0xFF, 0xD8]) {
                                bytes
                            } else {
                                let mut out = std::io::Cursor::new(Vec::new());
                                let _ = img.write_to(&mut out, image::ImageFormat::Png);
                                out.into_inner()
                            };
                            self.push_undo();
                            let at = ctx.input(|i| i.pointer.hover_pos()).map(|m| self.s2w(m)).unwrap_or([self.pg().width / 2.0, self.pg().height / 2.0]);
                            let id = self.doc.alloc_id();
                            let mut s = make_shape("internal.image", id, at[0], at[1]);
                            let scale = (400.0 / (img.width().max(img.height()) as f32)).min(1.0);
                            s.w = img.width() as f32 * scale;
                            s.h = img.height() as f32 * scale;
                            s.x = at[0] - s.w / 2.0;
                            s.y = at[1] - s.h / 2.0;
                            s.text.clear();
                            s.image = Some(base64::engine::general_purpose::STANDARD.encode(stored));
                            self.pg_mut().shapes.push(s);
                            self.sel = vec![id];
                        }
                    }
                }
                _ => {
                    if self.dirty {
                        self.set_status("Save or close the current drawing before dropping another one in");
                    } else {
                        self.open_path(p);
                    }
                }
            }
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.text_edit_focused() || self.editing.is_some() {
            return;
        }
        use egui::{Key, KeyboardShortcut, Modifiers};
        let cmd = Modifiers::COMMAND;
        let cs = Modifiers::COMMAND | Modifiers::SHIFT;
        let sc = |m: Modifiers, k: Key| ctx.input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(m, k)));
        if sc(cmd, Key::Z) {
            self.do_undo();
        }
        if sc(cmd, Key::Y) || sc(cs, Key::Z) {
            self.do_redo();
        }
        if sc(cmd, Key::S) {
            self.save();
        }
        if sc(cmd, Key::O) {
            self.open_dialog();
        }
        if sc(cmd, Key::N) {
            if self.dirty {
                self.dlg.confirm_new = true;
            } else {
                self.new_doc();
            }
        }
        if sc(cmd, Key::P) {
            self.print();
        }
        if sc(cmd, Key::A) {
            self.select_all();
        }
        if sc(cmd, Key::D) {
            self.duplicate();
        }
        if sc(cs, Key::G) {
            self.ungroup();
        } else if sc(cmd, Key::G) {
            self.group();
        }
        if sc(cs, Key::F) {
            self.z_order(2);
        }
        if sc(cs, Key::B) {
            self.z_order(-2);
        }
        if sc(cmd, Key::F) || sc(cmd, Key::H) {
            self.dlg.find = true;
        }
        if sc(cmd, Key::Num1) {
            self.tool = Tool::Pointer;
        }
        if sc(cmd, Key::Num2) {
            self.tool = Tool::Text;
        }
        if sc(cmd, Key::Num3) {
            self.tool = Tool::Connector;
        }
        if sc(cmd, Key::Num8) {
            self.tool = Tool::Rect;
        }
        if sc(cmd, Key::Num9) {
            self.tool = Tool::Ellipse;
        }
        if sc(cmd, Key::Num6) {
            self.tool = Tool::Line;
        }
        if sc(cmd, Key::Num4) {
            self.tool = Tool::Pencil;
        }
        if sc(cmd, Key::B) {
            self.edit_sel(|s| s.text_style.bold = !s.text_style.bold);
        }
        if sc(cmd, Key::I) {
            self.edit_sel(|s| s.text_style.italic = !s.text_style.italic);
        }
        if sc(cmd, Key::U) {
            self.edit_sel(|s| s.text_style.underline = !s.text_style.underline);
        }
        if sc(cmd, Key::L) {
            self.transform_sel(|s| s.angle = ((s.angle - 90.0 + 540.0) % 360.0) - 180.0);
        }
        if sc(cmd, Key::R) {
            self.transform_sel(|s| s.angle = ((s.angle + 90.0 + 540.0) % 360.0) - 180.0);
        }
        if sc(Modifiers::COMMAND | Modifiers::SHIFT, Key::W) || sc(Modifiers::NONE, Key::F6) {
            self.fit_page();
        }
        if sc(cmd, Key::Plus) || sc(cmd, Key::Equals) {
            self.zoom_step(1.25);
        }
        if sc(cmd, Key::Minus) {
            self.zoom_step(0.8);
        }
        if sc(cmd, Key::Num0) {
            let c = self.canvas_rect.center();
            self.set_zoom_about(1.0, c);
        }
        let (copy, cut, paste) = ctx.input(|i| {
            let mut c = (false, false, false);
            for e in &i.events {
                match e {
                    egui::Event::Copy => c.0 = true,
                    egui::Event::Cut => c.1 = true,
                    egui::Event::Paste(_) => c.2 = true,
                    _ => {}
                }
            }
            c
        });
        if copy {
            self.copy();
        }
        if cut {
            self.cut();
        }
        if paste {
            self.paste(20.0);
        }
        if sc(cmd, Key::C) {
            self.copy();
        }
        if sc(cmd, Key::X) {
            self.cut();
        }
        if sc(cmd, Key::V) {
            self.paste(20.0);
        }
        ctx.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::Delete) || i.consume_key(Modifiers::NONE, Key::Backspace) {
                self.delete_selection();
            }
            if i.consume_key(Modifiers::NONE, Key::F2) {
                if let Some(id) = self.sel.first().copied() {
                    self.begin_edit(id, false);
                }
            }
            if i.consume_key(Modifiers::NONE, Key::Escape) {
                self.sel.clear();
                self.tool = Tool::Pointer;
                self.format_painter = None;
            }
            if i.consume_key(Modifiers::CTRL, Key::PageDown) && self.page + 1 < self.doc.pages.len() {
                self.page += 1;
                self.sel.clear();
            }
            if i.consume_key(Modifiers::CTRL, Key::PageUp) && self.page > 0 {
                self.page -= 1;
                self.sel.clear();
            }
        });
        // Arrow keys nudge.
        let (dx, dy, shift) = ctx.input(|i| {
            let step = 1.0;
            let mut d = (0.0, 0.0);
            if i.key_pressed(Key::ArrowLeft) {
                d.0 -= step;
            }
            if i.key_pressed(Key::ArrowRight) {
                d.0 += step;
            }
            if i.key_pressed(Key::ArrowUp) {
                d.1 -= step;
            }
            if i.key_pressed(Key::ArrowDown) {
                d.1 += step;
            }
            (d.0, d.1, i.modifiers.shift)
        });
        if (dx != 0.0 || dy != 0.0) && !self.sel.is_empty() {
            let g = if shift { 1.0 } else { self.grid() };
            let ids = self.expand_groups(&self.sel.clone());
            self.push_undo();
            for id in ids {
                if let Some(s) = self.pg_mut().shape_mut(id) {
                    if s.locked {
                        continue;
                    }
                    s.x += dx * g;
                    s.y += dy * g;
                    if let Some(c) = &mut s.connector {
                        for e in [&mut c.start, &mut c.end] {
                            if e.glue.is_none() {
                                e.x += dx * g;
                                e.y += dy * g;
                            }
                        }
                    }
                }
            }
        } else if dx != 0.0 || dy != 0.0 {
            self.pan -= Vec2::new(dx, dy) * 40.0;
        }
    }

    // ------------------------------------------------------------------
    // Menus
    // ------------------------------------------------------------------

    fn menu_bar(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("File", |ui| {
            if ui.button("New\tCtrl+N").clicked() {
                if self.dirty {
                    self.dlg.confirm_new = true;
                } else {
                    self.new_doc();
                }
            }
            if ui.button("Open…\tCtrl+O").clicked() {
                self.open_dialog();
            }
            ui.menu_button("Open recent", |ui| {
                if self.recent.is_empty() {
                    ui.label("No recent files");
                }
                for r in self.recent.clone() {
                    if ui.button(&r).clicked() {
                        self.open_path(r.into());
                    }
                }
            });
            ui.separator();
            if ui.button("Save\tCtrl+S").clicked() {
                self.save();
            }
            if ui.button("Save as…").clicked() {
                self.save_as();
            }
            ui.separator();
            ui.menu_button("Export", |ui| {
                if ui.button("PDF (all pages)…").clicked() {
                    self.export_pdf();
                }
                if ui.button("PNG image (this page)…").clicked() {
                    self.dlg.export_png = true;
                }
                if ui.button("SVG image (this page)…").clicked() {
                    self.export_svg();
                }
                if ui.button("Visio drawing (.vsdx)…").clicked() {
                    self.export_vsdx();
                }
                if ui.button("Shape data report (.csv)…").clicked() {
                    self.export_report();
                }
            });
            if ui.button("Import Visio stencil (.vssx)…").clicked() {
                self.import_stencil_dialog();
            }
            ui.separator();
            if ui.button("Print…\tCtrl+P").clicked() {
                self.print();
            }
            if ui.button("Properties…").clicked() {
                self.dlg.props = true;
            }
            ui.separator();
            if ui.button("Exit").clicked() {
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
            }
        });
        ui.menu_button("Edit", |ui| {
            if ui.add_enabled(!self.undo.is_empty(), egui::Button::new("Undo\tCtrl+Z")).clicked() {
                self.do_undo();
            }
            if ui.add_enabled(!self.redo.is_empty(), egui::Button::new("Redo\tCtrl+Y")).clicked() {
                self.do_redo();
            }
            ui.separator();
            if ui.button("Cut\tCtrl+X").clicked() {
                self.cut();
            }
            if ui.button("Copy\tCtrl+C").clicked() {
                self.copy();
            }
            if ui.button("Paste\tCtrl+V").clicked() {
                self.paste(20.0);
            }
            if ui.button("Duplicate\tCtrl+D").clicked() {
                self.duplicate();
            }
            if ui.button("Delete\tDel").clicked() {
                self.delete_selection();
            }
            ui.separator();
            if ui.button("Select all\tCtrl+A").clicked() {
                self.select_all();
            }
            if ui.button("Find and replace…\tCtrl+F").clicked() {
                self.dlg.find = true;
            }
        });
        ui.menu_button("View", |ui| {
            ui.checkbox(&mut self.show_rulers, "Rulers");
            ui.checkbox(&mut self.show_grid, "Grid");
            ui.checkbox(&mut self.guides, "Dynamic alignment guides");
            ui.checkbox(&mut self.snap, "Snap to grid");
            ui.checkbox(&mut self.glue, "Glue connectors to shapes");
            ui.checkbox(&mut self.doc.pages[self.page].show_data, "Show shape data on page");
            ui.separator();
            if ui.button("Zoom in\tCtrl++").clicked() {
                self.zoom_step(1.25);
            }
            if ui.button("Zoom out\tCtrl+-").clicked() {
                self.zoom_step(0.8);
            }
            if ui.button("Actual size\tCtrl+0").clicked() {
                let c = self.canvas_rect.center();
                self.set_zoom_about(1.0, c);
            }
            if ui.button("Fit page\tCtrl+Shift+W").clicked() {
                self.fit_page();
            }
            if ui.button("Page width").clicked() {
                self.fit_width();
            }
            ui.separator();
            ui.horizontal(|ui| {
                ui.label("Units:");
                ui.radio_value(&mut self.units_mm, true, "Millimetres");
                ui.radio_value(&mut self.units_mm, false, "Inches");
            });
            if ui.checkbox(&mut self.dark, "Dark interface").changed() {
                self.apply_visuals(ui.ctx());
            }
        });
        ui.menu_button("Insert", |ui| {
            let c = [self.pg().width / 2.0, self.pg().height / 2.0];
            if ui.button("Picture…").clicked() {
                self.insert_image_dialog(c);
            }
            if ui.button("Text box").clicked() {
                self.tool = Tool::Text;
            }
            if ui.button("Container around selection").clicked() {
                self.container_around_selection();
            }
            if ui.button("Container").clicked() {
                self.add_shape_from_master("container.plain", c);
            }
            if ui.button("Swimlane").clicked() {
                self.add_shape_from_master("container.swimlane", c);
            }
            if ui.button("Callout").clicked() {
                self.add_shape_from_master("callout.speech", c);
            }
            ui.separator();
            if ui.button("New page").clicked() {
                self.add_page();
            }
            if ui.button("Duplicate page").clicked() {
                self.duplicate_page();
            }
        });
        ui.menu_button("Design", |ui| {
            ui.label(RichText::new("Theme (selection, or whole page)").weak());
            for (i, t) in THEMES.iter().enumerate() {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(Vec2::new(28.0, 14.0), Sense::hover());
                    ui.painter().rect_filled(r, CornerRadius::same(2), Color32::from_rgb(t.1[0], t.1[1], t.1[2]));
                    ui.painter().rect_stroke(r, CornerRadius::same(2), Stroke::new(1.5, Color32::from_rgb(t.2[0], t.2[1], t.2[2])), egui::StrokeKind::Inside);
                    if ui.button(t.0).clicked() {
                        self.apply_theme(i);
                    }
                });
            }
            ui.separator();
            if ui.button("Page setup…").clicked() {
                self.dlg.page_setup = true;
            }
            if ui.button("Re-layout page…").clicked() {
                self.dlg.layout = true;
            }
            ui.menu_button("Connector style for new connectors", |ui| {
                for r in [Routing::RightAngle, Routing::Straight, Routing::Curved] {
                    ui.radio_value(&mut self.default_routing, r, r.label());
                }
            });
        });
        ui.menu_button("Arrange", |ui| {
            ui.menu_button("Align", |ui| {
                for (i, l) in ["Left", "Centre", "Right", "Top", "Middle", "Bottom"].iter().enumerate() {
                    if ui.button(*l).clicked() {
                        self.align(i as u8);
                    }
                }
            });
            if ui.button("Distribute horizontally").clicked() {
                self.distribute(true);
            }
            if ui.button("Distribute vertically").clicked() {
                self.distribute(false);
            }
            if ui.button("Make same size").clicked() {
                self.same_size();
            }
            ui.separator();
            if ui.button("Bring to front\tCtrl+Shift+F").clicked() {
                self.z_order(2);
            }
            if ui.button("Bring forward").clicked() {
                self.z_order(1);
            }
            if ui.button("Send backward").clicked() {
                self.z_order(-1);
            }
            if ui.button("Send to back\tCtrl+Shift+B").clicked() {
                self.z_order(-2);
            }
            ui.separator();
            if ui.button("Group\tCtrl+G").clicked() {
                self.group();
            }
            if ui.button("Ungroup\tCtrl+Shift+G").clicked() {
                self.ungroup();
            }
            ui.separator();
            if ui.button("Rotate left 90°\tCtrl+L").clicked() {
                self.transform_sel(|s| s.angle = ((s.angle - 90.0 + 540.0) % 360.0) - 180.0);
            }
            if ui.button("Rotate right 90°\tCtrl+R").clicked() {
                self.transform_sel(|s| s.angle = ((s.angle + 90.0 + 540.0) % 360.0) - 180.0);
            }
            if ui.button("Flip horizontal").clicked() {
                self.transform_sel(|s| s.flip_x = !s.flip_x);
            }
            if ui.button("Flip vertical").clicked() {
                self.transform_sel(|s| s.flip_y = !s.flip_y);
            }
            ui.separator();
            if ui.button("Auto-layout…").clicked() {
                self.dlg.layout = true;
            }
        });
        ui.menu_button("Data", |ui| {
            if ui.button("Org chart from CSV…").clicked() {
                self.import_csv(true);
            }
            if ui.button("Flowchart from CSV…").clicked() {
                self.import_csv(false);
            }
            ui.separator();
            ui.checkbox(&mut self.doc.pages[self.page].show_data, "Show shape data on page");
            if ui.button("Shape data report (.csv)…").clicked() {
                self.export_report();
            }
        });
        ui.menu_button("Help", |ui| {
            if ui.button("Keyboard shortcuts").clicked() {
                self.dlg.shortcuts = true;
            }
            if ui.button("About Viswright").clicked() {
                self.dlg.about = true;
            }
        });
    }

    // ------------------------------------------------------------------
    // Ribbon toolbar
    // ------------------------------------------------------------------

    fn ribbon(&mut self, ui: &mut egui::Ui) {
        ui.add_space(2.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button("🗋").on_hover_text("New (Ctrl+N)").clicked() {
                if self.dirty {
                    self.dlg.confirm_new = true;
                } else {
                    self.new_doc();
                }
            }
            if ui.button("🗁").on_hover_text("Open (Ctrl+O)").clicked() {
                self.open_dialog();
            }
            if ui.button("💾").on_hover_text("Save (Ctrl+S)").clicked() {
                self.save();
            }
            if ui.add_enabled(!self.undo.is_empty(), egui::Button::new("⟲")).on_hover_text("Undo (Ctrl+Z)").clicked() {
                self.do_undo();
            }
            if ui.add_enabled(!self.redo.is_empty(), egui::Button::new("⟳")).on_hover_text("Redo (Ctrl+Y)").clicked() {
                self.do_redo();
            }
            ui.separator();
            for t in [Tool::Pointer, Tool::Connector, Tool::Text, Tool::Rect, Tool::Ellipse, Tool::Line, Tool::Pencil] {
                let hint = match t {
                    Tool::Pointer => "Pointer (Ctrl+1)",
                    Tool::Connector => "Connector (Ctrl+3)",
                    Tool::Text => "Text (Ctrl+2)",
                    Tool::Rect => "Rectangle (Ctrl+8)",
                    Tool::Ellipse => "Ellipse (Ctrl+9)",
                    Tool::Line => "Line (Ctrl+6)",
                    Tool::Pencil => "Freeform (Ctrl+4)",
                };
                if tool_button(ui, self.tool == t, t).on_hover_text(hint).clicked() {
                    self.tool = t;
                }
            }
            let fp = self.format_painter.is_some();
            if brush_button(ui, fp).on_hover_text("Format Painter: copy the selected shape's format, then click another shape").clicked() {
                if fp {
                    self.format_painter = None;
                } else if let Some(s) = self.first_selected() {
                    self.format_painter = Some((s.style.clone(), s.text_style.clone()));
                }
            }
            ui.separator();
            let has = !self.sel.is_empty();
            ui.add_enabled_ui(has, |ui| {
                let first = self.first_selected().cloned();
                if let Some(s) = first {
                    // Fill
                    let mut fill = c32(s.style.fill);
                    ui.label("Fill");
                    if egui::color_picker::color_edit_button_srgba(ui, &mut fill, egui::color_picker::Alpha::OnlyBlend).changed() {
                        let f = from_c32(fill);
                        self.edit_sel(|x| {
                            if !x.is_connector() {
                                x.style.fill = f;
                                if let Some(ps) = &mut x.paths {
                                    for p in ps {
                                        p.fill_color = None;
                                    }
                                }
                            }
                        });
                    }
                    let mut line = c32(s.style.line);
                    ui.label("Line");
                    if egui::color_picker::color_edit_button_srgba(ui, &mut line, egui::color_picker::Alpha::OnlyBlend).changed() {
                        let l = from_c32(line);
                        self.edit_sel(|x| x.style.line = l);
                    }
                    let mut lw = s.style.line_width;
                    if ui.add(egui::DragValue::new(&mut lw).range(0.0..=30.0).speed(0.1).suffix(" pt")).on_hover_text("Line weight").changed() {
                        self.edit_sel(|x| x.style.line_width = lw);
                    }
                    ui.separator();
                    let mut size = s.text_style.size;
                    if ui.add(egui::DragValue::new(&mut size).range(4.0..=200.0).speed(0.2).suffix(" pt")).on_hover_text("Font size").changed() {
                        self.edit_sel(|x| x.text_style.size = size);
                    }
                    let mut tc = c32(s.text_style.color);
                    if egui::color_picker::color_edit_button_srgba(ui, &mut tc, egui::color_picker::Alpha::Opaque).on_hover_text("Text colour").changed() {
                        let c = from_c32(tc);
                        self.edit_sel(|x| x.text_style.color = c);
                    }
                    if ui.selectable_label(s.text_style.bold, RichText::new("B").strong()).on_hover_text("Bold (Ctrl+B)").clicked() {
                        let v = !s.text_style.bold;
                        self.edit_sel(|x| x.text_style.bold = v);
                    }
                    if ui.selectable_label(s.text_style.italic, RichText::new("I").italics()).on_hover_text("Italic (Ctrl+I)").clicked() {
                        let v = !s.text_style.italic;
                        self.edit_sel(|x| x.text_style.italic = v);
                    }
                    if ui.selectable_label(s.text_style.underline, RichText::new("U").underline()).on_hover_text("Underline (Ctrl+U)").clicked() {
                        let v = !s.text_style.underline;
                        self.edit_sel(|x| x.text_style.underline = v);
                    }
                    for (a, icon) in [(HAlign::Left, "⬅"), (HAlign::Center, "↔"), (HAlign::Right, "➡")] {
                        if ui.selectable_label(s.text_style.halign == a, icon).on_hover_text("Text alignment").clicked() {
                            self.edit_sel(|x| x.text_style.halign = a);
                        }
                    }
                    if let Some(c) = &s.connector {
                        ui.separator();
                        let mut r = c.routing;
                        egui::ComboBox::from_id_salt("routing").selected_text(r.label()).width(100.0).show_ui(ui, |ui| {
                            for o in [Routing::RightAngle, Routing::Straight, Routing::Curved] {
                                ui.selectable_value(&mut r, o, o.label());
                            }
                        });
                        if r != c.routing {
                            self.edit_sel(|x| {
                                if let Some(cd) = &mut x.connector {
                                    cd.routing = r;
                                    cd.bend = 0.0;
                                }
                            });
                        }
                    }
                } else {
                    ui.label(RichText::new("Select a shape to format it").weak());
                }
            });
            ui.separator();
            if ui.button("Auto-layout").on_hover_text("Re-layout page").clicked() {
                self.dlg.layout = true;
            }
        });
        ui.add_space(2.0);
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            // Page tabs.
            for i in 0..self.doc.pages.len() {
                if let Some((ri, buf)) = &mut self.renaming_page {
                    if *ri == i {
                        let r = ui.add(egui::TextEdit::singleline(buf).desired_width(90.0));
                        r.request_focus();
                        if r.lost_focus() || ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            let name = buf.trim().to_string();
                            if !name.is_empty() {
                                self.push_undo();
                                self.doc.pages[i].name = name;
                            }
                            self.renaming_page = None;
                        }
                        continue;
                    }
                }
                let name = self.doc.pages[i].name.clone();
                let r = ui.selectable_label(self.page == i, &name);
                if r.clicked() {
                    self.commit_text();
                    self.page = i;
                    self.sel.clear();
                }
                if r.double_clicked() {
                    self.renaming_page = Some((i, name.clone()));
                }
                r.context_menu(|ui| {
                    self.page = i;
                    if ui.button("Rename").clicked() {
                        self.renaming_page = Some((i, name.clone()));
                    }
                    if ui.button("Duplicate").clicked() {
                        self.duplicate_page();
                    }
                    if ui.button("Move left").clicked() {
                        self.move_page(-1);
                    }
                    if ui.button("Move right").clicked() {
                        self.move_page(1);
                    }
                    if ui.add_enabled(self.doc.pages.len() > 1, egui::Button::new("Delete")).clicked() {
                        self.delete_page();
                    }
                    if ui.button("Page setup…").clicked() {
                        self.dlg.page_setup = true;
                    }
                });
            }
            if ui.button("➕").on_hover_text("Insert page").clicked() {
                self.add_page();
            }
            ui.separator();
            let sel = self.selected_shapes();
            let info = match sel.len() {
                0 => self.status.clone(),
                1 => {
                    let s = sel[0];
                    if s.is_connector() {
                        "Connector".to_string()
                    } else {
                        format!("W {}  H {}  Angle {:.0}°", self.fmt_len(s.w), self.fmt_len(s.h), s.angle)
                    }
                }
                n => format!("{n} shapes selected"),
            };
            ui.label(info);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Fit").on_hover_text("Fit page to window").clicked() {
                    self.fit_page();
                }
                let mut z = self.zoom * 100.0;
                if ui.add(egui::Slider::new(&mut z, 5.0..=800.0).logarithmic(true).suffix("%").show_value(true)).changed() {
                    let c = self.canvas_rect.center();
                    self.set_zoom_about(z / 100.0, c);
                }
                ui.label(format!("Page {} of {}", self.page + 1, self.doc.pages.len()));
            });
        });
    }

    // ------------------------------------------------------------------
    // Shapes panel
    // ------------------------------------------------------------------

    fn preview_tile(&self, ui: &mut egui::Ui, shape: &Shape, label: &str, item: StencilItem, id: egui::Id) -> egui::Response {
        let size = Vec2::new(62.0, 58.0);
        let _ = id;
        let inner = {
            let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
            if resp.drag_started() || resp.dragged() {
                resp.dnd_set_drag_payload(item);
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            }
            let p = ui.painter();
            if resp.hovered() {
                p.rect_filled(rect, CornerRadius::same(4), ui.visuals().widgets.hovered.bg_fill);
            }
            let icon = Rect::from_center_size(rect.center_top() + Vec2::new(0.0, 19.0), Vec2::new(44.0, 30.0));
            let geom = stencils::geom_of(shape);
            let label_below = geometry::label_below(geom);
            let mut s = shape.clone();
            let k = (icon.width() / s.w).min(icon.height() / s.h);
            s.w *= k;
            s.h *= k;
            s.x = 0.0;
            s.y = 0.0;
            let off = icon.center() - Vec2::new(s.w / 2.0, s.h / 2.0);
            for sp in geometry::outline(geom, &s) {
                let pts: Vec<Pos2> = sp.pts.iter().map(|q| off + Vec2::new(q[0], q[1])).collect();
                if sp.fill && sp.closed && pts.len() >= 3 {
                    let fill = if sp.shade { crate::export::shade(s.style.fill) } else { sp.fill_c.unwrap_or(s.style.fill) };
                    let v: Vec<[f32; 2]> = pts.iter().map(|p| [p.x, p.y]).collect();
                    let mut mesh = egui::epaint::Mesh::default();
                    for p in &pts {
                        mesh.colored_vertex(*p, c32(fill));
                    }
                    for t in geometry::triangulate(&v) {
                        mesh.add_triangle(t[0], t[1], t[2]);
                    }
                    p.add(egui::Shape::mesh(mesh));
                }
                if sp.stroke {
                    let col = sp.line_c.unwrap_or(s.style.line);
                    let col = if col.is_none() { Rgba::rgb(150, 150, 150) } else { col };
                    if sp.closed {
                        p.add(egui::Shape::closed_line(pts, Stroke::new(1.0, c32(col))));
                    } else {
                        p.add(egui::Shape::line(pts, Stroke::new(1.0, c32(col))));
                    }
                }
            }
            if geom == geometry::Geom::Text {
                p.text(icon.center(), egui::Align2::CENTER_CENTER, "Aa", egui::FontId::proportional(14.0), ui.visuals().text_color());
            }
            let _ = label_below;
            let galley = p.layout(label.to_string(), egui::FontId::proportional(9.5), ui.visuals().text_color(), size.x - 2.0);
            let tpos = Pos2::new(rect.center().x - galley.size().x / 2.0, rect.min.y + 38.0);
            p.galley(tpos, galley, ui.visuals().text_color());
            resp.on_hover_text(label)
        };
        inner
    }

    fn shapes_panel(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Shapes").strong().size(15.0));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("More shapes…").on_hover_text("Import Visio stencils (.vssx, .vssm) or the masters of a .vsdx drawing").clicked() {
                    self.import_stencil_dialog();
                }
            });
        });
        ui.add(egui::TextEdit::singleline(&mut self.stencil_filter).hint_text("🔍 Search shapes").desired_width(f32::INFINITY));
        ui.add_space(4.0);
        let filter = self.stencil_filter.to_lowercase();
        let centre = [self.pg().width / 2.0, self.pg().height / 2.0];
        let mut add_builtin: Option<&'static str> = None;
        let mut add_user: Option<(usize, usize)> = None;
        let mut remove_stencil: Option<usize> = None;
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            // Imported Visio stencils.
            if !self.user_stencils.is_empty() {
                for (si, st) in self.user_stencils.iter().enumerate() {
                    let matching: Vec<(usize, &stencils::UserMaster)> = st.masters.iter().enumerate().filter(|(_, m)| filter.is_empty() || m.name.to_lowercase().contains(&filter)).collect();
                    if matching.is_empty() {
                        continue;
                    }
                    let header = egui::CollapsingHeader::new(RichText::new(format!("★ {}", st.name)).strong()).id_salt(("user", si)).default_open(true);
                    let r = header.show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
                            for (mi, m) in matching {
                                let s = m.instantiate(0, 0.0, 0.0);
                                if self.preview_tile(ui, &s, &m.name, StencilItem::User(si, mi), egui::Id::unique(("um", si, mi))).clicked() {
                                    add_user = Some((si, mi));
                                }
                            }
                        });
                    });
                    r.header_response.context_menu(|ui| {
                        if ui.button("Remove this stencil").clicked() {
                            remove_stencil = Some(si);
                        }
                    });
                }
                ui.separator();
            }
            for cat in CATEGORIES {
                let items: Vec<&stencils::Master> = stencils::masters().iter().filter(|m| m.category == *cat && (filter.is_empty() || m.name.to_lowercase().contains(&filter) || cat.to_lowercase().contains(&filter))).collect();
                if items.is_empty() {
                    continue;
                }
                egui::CollapsingHeader::new(RichText::new(*cat).strong()).default_open(*cat == "Basic Shapes" || *cat == "Flowchart" || !filter.is_empty()).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(2.0, 2.0);
                        for m in items {
                            let s = make_shape(m.key, 0, 0.0, 0.0);
                            if self.preview_tile(ui, &s, m.name, StencilItem::Builtin(m.key), egui::Id::unique(("bm", m.key))).clicked() {
                                add_builtin = Some(m.key);
                            }
                        }
                    });
                });
            }
            ui.add_space(8.0);
            ui.label(RichText::new("Drag shapes onto the page, or click to add. Drop .vssx stencil files on the window to import Visio shapes.").small().weak());
        });
        if let Some(k) = add_builtin {
            self.add_shape_from_master(k, centre);
        }
        if let Some((a, b)) = add_user {
            self.add_user_master(a, b, centre);
        }
        if let Some(i) = remove_stencil {
            self.user_stencils.remove(i);
        }
    }

    // ------------------------------------------------------------------
    // Format panel
    // ------------------------------------------------------------------

    fn format_panel(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            for (t, l) in [(RightTab::Shape, "Shape"), (RightTab::Text, "Text"), (RightTab::Data, "Data"), (RightTab::Arrange, "Arrange"), (RightTab::Layers, "Layers"), (RightTab::Page, "Page")] {
                ui.selectable_value(&mut self.right_tab, t, l);
            }
        });
        ui.separator();
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| match self.right_tab {
            RightTab::Shape => self.tab_shape(ui),
            RightTab::Text => self.tab_text(ui),
            RightTab::Data => self.tab_data(ui),
            RightTab::Arrange => self.tab_arrange(ui),
            RightTab::Layers => self.tab_layers(ui),
            RightTab::Page => self.tab_page(ui),
        });
    }

    fn no_selection(ui: &mut egui::Ui) {
        ui.add_space(8.0);
        ui.label(RichText::new("Select a shape to see its properties.").weak());
    }

    fn tab_shape(&mut self, ui: &mut egui::Ui) {
        let Some(s) = self.first_selected().cloned() else {
            Self::no_selection(ui);
            return;
        };
        small_heading(ui, "Fill");
        let mut no_fill = s.style.fill.is_none();
        ui.horizontal(|ui| {
            if ui.checkbox(&mut no_fill, "No fill").changed() {
                let v = if no_fill { Rgba::NONE } else { Rgba::WHITE };
                self.edit_sel(|x| x.style.fill = v);
            }
            let mut fill = c32(s.style.fill);
            if egui::color_picker::color_edit_button_srgba(ui, &mut fill, egui::color_picker::Alpha::OnlyBlend).changed() {
                let f = from_c32(fill);
                self.edit_sel(|x| x.style.fill = f);
            }
        });
        let mut alpha = s.style.fill.3 as f32 / 255.0 * 100.0;
        if !no_fill && ui.add(egui::Slider::new(&mut alpha, 0.0..=100.0).text("Opacity %")).changed() {
            let a = (alpha / 100.0 * 255.0) as u8;
            self.edit_sel(|x| x.style.fill.3 = a);
        }
        let mut shadow = s.style.shadow;
        if ui.checkbox(&mut shadow, "Shadow").changed() {
            self.edit_sel(|x| x.style.shadow = shadow);
        }
        small_heading(ui, "Line");
        ui.horizontal(|ui| {
            let mut no_line = s.style.line.is_none();
            if ui.checkbox(&mut no_line, "No line").changed() {
                let v = if no_line { Rgba::NONE } else { Rgba::BLACK };
                self.edit_sel(|x| x.style.line = v);
            }
            let mut line = c32(s.style.line);
            if egui::color_picker::color_edit_button_srgba(ui, &mut line, egui::color_picker::Alpha::OnlyBlend).changed() {
                let l = from_c32(line);
                self.edit_sel(|x| x.style.line = l);
            }
        });
        let mut lw = s.style.line_width;
        if ui.add(egui::Slider::new(&mut lw, 0.0..=20.0).text("Weight")).changed() {
            self.edit_sel(|x| x.style.line_width = lw);
        }
        let mut dash = s.style.dash;
        egui::ComboBox::from_label("Dash").selected_text(dash.label()).show_ui(ui, |ui| {
            for d in Dash::ALL {
                ui.selectable_value(&mut dash, d, d.label());
            }
        });
        if dash != s.style.dash {
            self.edit_sel(|x| x.style.dash = dash);
        }
        if !s.is_connector() {
            let mut r = s.style.rounding;
            if ui.add(egui::Slider::new(&mut r, 0.0..=60.0).text("Rounding")).changed() {
                self.edit_sel(|x| x.style.rounding = r);
            }
        }
        if let Some(c) = &s.connector {
            small_heading(ui, "Connector");
            let mut cd = c.clone();
            egui::ComboBox::from_label("Route").selected_text(cd.routing.label()).show_ui(ui, |ui| {
                for o in [Routing::RightAngle, Routing::Straight, Routing::Curved] {
                    ui.selectable_value(&mut cd.routing, o, o.label());
                }
            });
            egui::ComboBox::from_label("Begin").selected_text(cd.arrow_start.label()).show_ui(ui, |ui| {
                for a in Arrow::ALL {
                    ui.selectable_value(&mut cd.arrow_start, a, a.label());
                }
            });
            egui::ComboBox::from_label("End").selected_text(cd.arrow_end.label()).show_ui(ui, |ui| {
                for a in Arrow::ALL {
                    ui.selectable_value(&mut cd.arrow_end, a, a.label());
                }
            });
            ui.add(egui::Slider::new(&mut cd.arrow_size, 0.5..=3.0).text("Arrow size"));
            if ui.button("Reverse direction").clicked() {
                std::mem::swap(&mut cd.start, &mut cd.end);
                std::mem::swap(&mut cd.arrow_start, &mut cd.arrow_end);
            }
            if ui.button("Unglue both ends").clicked() {
                cd.start.glue = None;
                cd.end.glue = None;
            }
            if cd != *c {
                if cd.routing != c.routing {
                    cd.bend = 0.0;
                }
                let id = s.id;
                self.push_undo();
                if let Some(x) = self.pg_mut().shape_mut(id) {
                    x.connector = Some(cd);
                }
                crate::route::refresh(self.pg_mut());
            }
        } else {
            small_heading(ui, "Size and position");
            let f = self.unit_factor();
            let unit = self.unit_name();
            let mut vals = [s.x / f, s.y / f, s.w / f, s.h / f, s.angle];
            let mut changed = false;
            egui::Grid::new("pos").num_columns(2).show(ui, |ui| {
                for (i, l) in ["X", "Y", "Width", "Height"].iter().enumerate() {
                    ui.label(*l);
                    changed |= ui.add(egui::DragValue::new(&mut vals[i]).speed(0.5).max_decimals(2).suffix(format!(" {unit}"))).changed();
                    ui.end_row();
                }
                ui.label("Angle");
                changed |= ui.add(egui::DragValue::new(&mut vals[4]).speed(1.0).range(-180.0..=180.0).suffix("°")).changed();
                ui.end_row();
            });
            if changed {
                let id = s.id;
                self.push_undo();
                if let Some(x) = self.pg_mut().shape_mut(id) {
                    x.x = vals[0] * f;
                    x.y = vals[1] * f;
                    x.w = (vals[2] * f).max(1.0);
                    x.h = (vals[3] * f).max(1.0);
                    x.angle = vals[4];
                }
            }
            let mut locked = s.locked;
            if ui.checkbox(&mut locked, "Lock position and size").changed() {
                self.edit_sel(|x| x.locked = locked);
            }
            if s.image.is_some() && ui.button("Reset picture aspect ratio").clicked() {
                if let Some((_, t)) = self.textures.get(&s.id) {
                    let sz = t.resolution_vec2();
                    let ratio = sz.x / sz.y.max(1.0);
                    self.edit_sel(|x| x.h = x.w / ratio);
                }
            }
        }
    }

    fn tab_text(&mut self, ui: &mut egui::Ui) {
        let Some(s) = self.first_selected().cloned() else {
            Self::no_selection(ui);
            return;
        };
        small_heading(ui, "Text");
        let mut text = s.text.clone();
        let r = ui.add(egui::TextEdit::multiline(&mut text).desired_rows(4).desired_width(f32::INFINITY));
        if r.changed() {
            let id = s.id;
            if r.gained_focus() || self.undo.last().map(|_| true).unwrap_or(true) {
                // Coalesce typing into the panel into one undo step per focus.
            }
            if let Some(x) = self.pg_mut().shape_mut(id) {
                x.text = text;
            }
            self.dirty = true;
        }
        if r.gained_focus() {
            self.push_undo();
        }
        ui.label(RichText::new("Tip: a line with just --- draws a compartment divider (UML classes, entities).").small().weak());
        small_heading(ui, "Font");
        let mut ts = s.text_style.clone();
        ui.add(egui::Slider::new(&mut ts.size, 4.0..=96.0).text("Size"));
        ui.horizontal(|ui| {
            ui.toggle_value(&mut ts.bold, RichText::new("B").strong());
            ui.toggle_value(&mut ts.italic, RichText::new("I").italics());
            ui.toggle_value(&mut ts.underline, RichText::new("U").underline());
            ui.toggle_value(&mut ts.monospace, "Mono");
            let mut c = c32(ts.color);
            if egui::color_picker::color_edit_button_srgba(ui, &mut c, egui::color_picker::Alpha::Opaque).changed() {
                ts.color = from_c32(c);
            }
        });
        ui.horizontal(|ui| {
            ui.label("Horizontal");
            ui.selectable_value(&mut ts.halign, HAlign::Left, "Left");
            ui.selectable_value(&mut ts.halign, HAlign::Center, "Centre");
            ui.selectable_value(&mut ts.halign, HAlign::Right, "Right");
        });
        ui.horizontal(|ui| {
            ui.label("Vertical");
            ui.selectable_value(&mut ts.valign, VAlign::Top, "Top");
            ui.selectable_value(&mut ts.valign, VAlign::Middle, "Middle");
            ui.selectable_value(&mut ts.valign, VAlign::Bottom, "Bottom");
        });
        if ts != s.text_style {
            self.edit_sel(move |x| x.text_style = ts.clone());
        }
    }

    fn tab_data(&mut self, ui: &mut egui::Ui) {
        let Some(s) = self.first_selected().cloned() else {
            Self::no_selection(ui);
            return;
        };
        small_heading(ui, "Shape data");
        let mut data = s.data.clone();
        let mut remove = None;
        egui::Grid::new("data").num_columns(3).striped(true).show(ui, |ui| {
            for (i, d) in data.iter_mut().enumerate() {
                ui.add(egui::TextEdit::singleline(&mut d.label).desired_width(80.0));
                ui.add(egui::TextEdit::singleline(&mut d.value).desired_width(110.0));
                if ui.small_button("✕").clicked() {
                    remove = Some(i);
                }
                ui.end_row();
            }
        });
        if let Some(i) = remove {
            data.remove(i);
        }
        if ui.button("➕ Add field").clicked() {
            data.push(DataField { label: format!("Field {}", data.len() + 1), value: String::new() });
        }
        small_heading(ui, "Hyperlink");
        let mut link = s.hyperlink.clone();
        ui.add(egui::TextEdit::singleline(&mut link).hint_text("https://… (Ctrl+click shape to open)").desired_width(f32::INFINITY));
        small_heading(ui, "Comment");
        let mut comment = s.comment.clone();
        ui.add(egui::TextEdit::multiline(&mut comment).desired_rows(3).desired_width(f32::INFINITY));
        if data != s.data || link != s.hyperlink || comment != s.comment {
            let id = s.id;
            let structural = data.len() != s.data.len();
            if structural {
                self.push_undo();
            }
            if let Some(x) = self.pg_mut().shape_mut(id) {
                x.data = data;
                x.hyperlink = link;
                x.comment = comment;
            }
            self.dirty = true;
        }
        ui.add_space(6.0);
        ui.checkbox(&mut self.doc.pages[self.page].show_data, "Show data on the page");
    }

    fn tab_arrange(&mut self, ui: &mut egui::Ui) {
        small_heading(ui, "Align (to first selected)");
        ui.horizontal_wrapped(|ui| {
            for (i, l) in ["Left", "Centre", "Right", "Top", "Middle", "Bottom"].iter().enumerate() {
                if ui.button(*l).clicked() {
                    self.align(i as u8);
                }
            }
        });
        small_heading(ui, "Distribute and size");
        ui.horizontal_wrapped(|ui| {
            if ui.button("Horizontally").clicked() {
                self.distribute(true);
            }
            if ui.button("Vertically").clicked() {
                self.distribute(false);
            }
            if ui.button("Same size").clicked() {
                self.same_size();
            }
        });
        small_heading(ui, "Order");
        ui.horizontal_wrapped(|ui| {
            if ui.button("Front").clicked() {
                self.z_order(2);
            }
            if ui.button("Forward").clicked() {
                self.z_order(1);
            }
            if ui.button("Backward").clicked() {
                self.z_order(-1);
            }
            if ui.button("Back").clicked() {
                self.z_order(-2);
            }
        });
        small_heading(ui, "Group");
        ui.horizontal(|ui| {
            if ui.button("Group").clicked() {
                self.group();
            }
            if ui.button("Ungroup").clicked() {
                self.ungroup();
            }
            if ui.button("Container").clicked() {
                self.container_around_selection();
            }
        });
        small_heading(ui, "Rotate and flip");
        ui.horizontal_wrapped(|ui| {
            if ui.button("⟲ 90°").clicked() {
                self.transform_sel(|s| s.angle = ((s.angle - 90.0 + 540.0) % 360.0) - 180.0);
            }
            if ui.button("⟳ 90°").clicked() {
                self.transform_sel(|s| s.angle = ((s.angle + 90.0 + 540.0) % 360.0) - 180.0);
            }
            if ui.button("Flip H").clicked() {
                self.transform_sel(|s| s.flip_x = !s.flip_x);
            }
            if ui.button("Flip V").clicked() {
                self.transform_sel(|s| s.flip_y = !s.flip_y);
            }
        });
        if !self.sel.is_empty() {
            small_heading(ui, "Layer");
            let layers = self.pg().layers.clone();
            let cur = self.first_selected().map(|s| s.layer).unwrap_or(0);
            let mut l = cur;
            egui::ComboBox::from_id_salt("shape_layer").selected_text(layers.iter().find(|x| x.id == cur).map(|x| x.name.clone()).unwrap_or_default()).show_ui(ui, |ui| {
                for la in &layers {
                    ui.selectable_value(&mut l, la.id, &la.name);
                }
            });
            if l != cur {
                self.edit_sel(|s| s.layer = l);
            }
        }
    }

    fn tab_layers(&mut self, ui: &mut egui::Ui) {
        small_heading(ui, "Layers on this page");
        let mut layers = self.pg().layers.clone();
        let mut active = self.pg().active_layer;
        let mut remove = None;
        egui::Grid::new("layers").num_columns(5).striped(true).show(ui, |ui| {
            ui.label("Active");
            ui.label("Name");
            ui.label("👁");
            ui.label("🔒");
            ui.label("🖶");
            ui.end_row();
            for (i, l) in layers.iter_mut().enumerate() {
                ui.radio_value(&mut active, l.id, "");
                ui.add(egui::TextEdit::singleline(&mut l.name).desired_width(90.0));
                ui.checkbox(&mut l.visible, "").on_hover_text("Visible");
                ui.checkbox(&mut l.locked, "").on_hover_text("Locked (cannot be selected)");
                ui.checkbox(&mut l.print, "").on_hover_text("Print and export");
                if i > 0 && ui.small_button("✕").clicked() {
                    remove = Some(i);
                }
                ui.end_row();
            }
        });
        if ui.button("➕ New layer").clicked() {
            let id = layers.iter().map(|l| l.id).max().unwrap_or(0) + 1;
            layers.push(Layer { id, name: format!("Layer {id}"), visible: true, locked: false, print: true });
            active = id;
        }
        if let Some(i) = remove {
            let gone = layers.remove(i).id;
            let page = self.pg_mut();
            for s in &mut page.shapes {
                if s.layer == gone {
                    s.layer = 0;
                }
            }
            if active == gone {
                active = 0;
            }
        }
        if layers != self.pg().layers || active != self.pg().active_layer {
            self.push_undo();
            let p = self.pg_mut();
            p.layers = layers;
            p.active_layer = active;
        }
        ui.add_space(6.0);
        ui.label(RichText::new("New shapes go on the active layer. Removing a layer moves its shapes to Default.").small().weak());
        if !self.sel.is_empty() {
            let act = self.pg().active_layer;
            if ui.button("Move selection to active layer").clicked() {
                self.edit_sel(|s| s.layer = act);
            }
        }
    }

    fn tab_page(&mut self, ui: &mut egui::Ui) {
        small_heading(ui, "Page");
        let mut name = self.pg().name.clone();
        if ui.text_edit_singleline(&mut name).changed() {
            self.pg_mut().name = name;
            self.dirty = true;
        }
        ui.label(format!("Size: {} × {}", self.fmt_len(self.pg().width), self.fmt_len(self.pg().height)));
        if ui.button("Page setup…").clicked() {
            self.dlg.page_setup = true;
        }
        let mut bg = c32(self.pg().background);
        ui.horizontal(|ui| {
            ui.label("Background");
            if egui::color_picker::color_edit_button_srgba(ui, &mut bg, egui::color_picker::Alpha::Opaque).changed() {
                self.push_undo();
                self.pg_mut().background = from_c32(bg);
            }
        });
        small_heading(ui, "Theme");
        ui.horizontal_wrapped(|ui| {
            for (i, t) in THEMES.iter().enumerate() {
                let (r, resp) = ui.allocate_exact_size(Vec2::new(34.0, 22.0), Sense::click());
                ui.painter().rect_filled(r, CornerRadius::same(3), Color32::from_rgb(t.1[0], t.1[1], t.1[2]));
                ui.painter().rect_stroke(r, CornerRadius::same(3), Stroke::new(2.0, Color32::from_rgb(t.2[0], t.2[1], t.2[2])), egui::StrokeKind::Inside);
                if resp.on_hover_text(t.0).clicked() {
                    self.apply_theme(i);
                }
            }
        });
        small_heading(ui, "Layout");
        if ui.button("Re-layout page…").clicked() {
            self.dlg.layout = true;
        }
        small_heading(ui, "Statistics");
        let pg = self.pg();
        ui.label(format!("{} shapes, {} connectors", pg.shapes.iter().filter(|s| !s.is_connector()).count(), pg.shapes.iter().filter(|s| s.is_connector()).count()));
    }

    // ------------------------------------------------------------------
    // Dialogs
    // ------------------------------------------------------------------

    fn dialogs(&mut self, ctx: &egui::Context) {
        if self.dlg.page_setup {
            let mut open = true;
            egui::Window::new("Page setup").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
                let (w, h) = (self.pg().width, self.pg().height);
                let landscape = w > h;
                ui.label("Paper size");
                ui.horizontal_wrapped(|ui| {
                    for (n, pw, ph) in PAGE_SIZES {
                        let (nw, nh) = if landscape { (pw.max(*ph), pw.min(*ph)) } else { (pw.min(*ph), pw.max(*ph)) };
                        let cur = (w - nw).abs() < 0.5 && (h - nh).abs() < 0.5;
                        if ui.selectable_label(cur, *n).clicked() {
                            self.push_undo();
                            let p = self.pg_mut();
                            p.width = nw;
                            p.height = nh;
                            self.fit_pending = true;
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("Orientation");
                    if ui.selectable_label(!landscape, "Portrait").clicked() && landscape {
                        self.push_undo();
                        let p = self.pg_mut();
                        std::mem::swap(&mut p.width, &mut p.height);
                        self.fit_pending = true;
                    }
                    if ui.selectable_label(landscape, "Landscape").clicked() && !landscape {
                        self.push_undo();
                        let p = self.pg_mut();
                        std::mem::swap(&mut p.width, &mut p.height);
                        self.fit_pending = true;
                    }
                });
                ui.separator();
                let f = self.unit_factor();
                let unit = self.unit_name();
                ui.horizontal(|ui| {
                    ui.label("Custom");
                    ui.add(egui::DragValue::new(&mut self.dlg.custom_w).range(10.0..=5000.0).suffix(format!(" {unit}")));
                    ui.label("×");
                    ui.add(egui::DragValue::new(&mut self.dlg.custom_h).range(10.0..=5000.0).suffix(format!(" {unit}")));
                    if ui.button("Apply").clicked() {
                        let (cw, ch) = (self.dlg.custom_w * f, self.dlg.custom_h * f);
                        self.push_undo();
                        let p = self.pg_mut();
                        p.width = cw;
                        p.height = ch;
                        self.fit_pending = true;
                    }
                });
                if ui.button("Size page to fit drawing").clicked() {
                    let pg = self.pg();
                    let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
                    for s in &pg.shapes {
                        let sb = geometry::page_bounds(s);
                        b = [b[0].min(sb[0]), b[1].min(sb[1]), b[2].max(sb[2]), b[3].max(sb[3])];
                    }
                    if b[0] < f32::MAX {
                        self.push_undo();
                        let m = 24.0;
                        let (dx, dy) = (m - b[0], m - b[1]);
                        let p = self.pg_mut();
                        for s in &mut p.shapes {
                            s.x += dx;
                            s.y += dy;
                            if let Some(c) = &mut s.connector {
                                c.start.x += dx;
                                c.start.y += dy;
                                c.end.x += dx;
                                c.end.y += dy;
                            }
                        }
                        p.width = b[2] - b[0] + 2.0 * m;
                        p.height = b[3] - b[1] + 2.0 * m;
                        crate::route::refresh(p);
                        self.fit_pending = true;
                    }
                }
            });
            self.dlg.page_setup &= open;
        }
        if self.dlg.find {
            let mut open = true;
            egui::Window::new("Find and replace").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
                egui::Grid::new("fr").num_columns(2).show(ui, |ui| {
                    ui.label("Find");
                    let r = ui.text_edit_singleline(&mut self.dlg.find_text);
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        self.find_next();
                    }
                    ui.end_row();
                    ui.label("Replace with");
                    ui.text_edit_singleline(&mut self.dlg.replace_text);
                    ui.end_row();
                });
                ui.checkbox(&mut self.dlg.match_case, "Match case");
                ui.horizontal(|ui| {
                    if ui.button("Find next").clicked() {
                        self.find_next();
                    }
                    if ui.button("Replace all").clicked() {
                        self.replace_all();
                    }
                });
                ui.label(RichText::new(&self.status).weak());
            });
            self.dlg.find &= open;
        }
        if self.dlg.props {
            let mut open = true;
            egui::Window::new("Document properties").open(&mut open).collapsible(false).show(ctx, |ui| {
                let mut p = self.doc.props.clone();
                egui::Grid::new("props").num_columns(2).show(ui, |ui| {
                    for (l, v) in [("Title", &mut p.title), ("Subject", &mut p.subject), ("Author", &mut p.author), ("Company", &mut p.company), ("Keywords", &mut p.keywords)] {
                        ui.label(l);
                        ui.text_edit_singleline(v);
                        ui.end_row();
                    }
                    ui.label("Description");
                    ui.text_edit_multiline(&mut p.description);
                    ui.end_row();
                });
                if p != self.doc.props {
                    self.doc.props = p;
                    self.dirty = true;
                }
            });
            self.dlg.props &= open;
        }
        if self.dlg.layout {
            let mut open = true;
            egui::Window::new("Re-layout page").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
                for k in LayoutKind::ALL {
                    ui.radio_value(&mut self.dlg.layout_kind, k, k.label());
                }
                ui.checkbox(&mut self.dlg.layout_selection_only, "Selected shapes only");
                ui.label(RichText::new("Shapes are arranged by how their connectors link them; containers and locked shapes stay put.").small().weak());
                if ui.button("Apply").clicked() {
                    self.push_undo();
                    let only: std::collections::HashSet<u64> = if self.dlg.layout_selection_only { self.sel.iter().copied().collect() } else { Default::default() };
                    let k = self.dlg.layout_kind;
                    layout::layout(self.pg_mut(), k, &only);
                    self.fit_pending = true;
                }
            });
            self.dlg.layout &= open;
        }
        if self.dlg.export_png {
            let mut open = true;
            let mut go = false;
            egui::Window::new("Export PNG").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
                ui.add(egui::Slider::new(&mut self.dlg.png_scale, 0.5..=6.0).text("Scale"));
                let (w, h) = (self.pg().width * self.dlg.png_scale, self.pg().height * self.dlg.png_scale);
                ui.label(format!("{:.0} × {:.0} pixels", w, h));
                ui.checkbox(&mut self.dlg.png_transparent, "Transparent background");
                if ui.button("Export…").clicked() {
                    go = true;
                }
            });
            if go {
                self.export_png();
                open = false;
            }
            self.dlg.export_png = open;
        }
        if self.dlg.about {
            let mut open = true;
            egui::Window::new("About Viswright").open(&mut open).collapsible(false).resizable(false).show(ctx, |ui| {
                ui.heading("Viswright");
                ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
                ui.label("A clean-room diagramming application written in Rust.");
                ui.label("Opens and saves Visio .vsdx drawings and imports Visio .vssx stencils.");
                ui.label("Not affiliated with or endorsed by Microsoft. Visio is a trademark of Microsoft Corporation.");
            });
            self.dlg.about &= open;
        }
        if self.dlg.shortcuts {
            let mut open = true;
            egui::Window::new("Keyboard shortcuts").open(&mut open).collapsible(false).show(ctx, |ui| {
                egui::Grid::new("keys").num_columns(2).striped(true).show(ui, |ui| {
                    for (k, d) in [
                        ("Ctrl+1 / 2 / 3", "Pointer / Text / Connector tool"),
                        ("Ctrl+8 / 9 / 6 / 4", "Rectangle / Ellipse / Line / Freeform"),
                        ("Ctrl+Z / Ctrl+Y", "Undo / Redo"),
                        ("Ctrl+C / X / V / D", "Copy / Cut / Paste / Duplicate"),
                        ("Del", "Delete"),
                        ("F2 or double-click", "Edit text"),
                        ("Ctrl+G / Ctrl+Shift+G", "Group / Ungroup"),
                        ("Ctrl+Shift+F / B", "Bring to front / Send to back"),
                        ("Ctrl+L / Ctrl+R", "Rotate left / right 90°"),
                        ("Ctrl+B / I / U", "Bold / Italic / Underline"),
                        ("Arrow keys", "Nudge by grid (Shift: 1 unit)"),
                        ("Ctrl+wheel", "Zoom"),
                        ("Wheel / Shift+wheel", "Scroll vertically / horizontally"),
                        ("Middle or right drag, Space+drag", "Pan"),
                        ("Ctrl+Shift+W, F6", "Fit page"),
                        ("Ctrl+F", "Find and replace"),
                        ("Ctrl+P", "Print"),
                        ("Shift while dragging", "Constrain / keep proportions / 15° steps"),
                        ("Alt while dragging", "No snapping or glue"),
                        ("Ctrl+click", "Open a shape's hyperlink"),
                    ] {
                        ui.label(RichText::new(k).strong());
                        ui.label(d);
                        ui.end_row();
                    }
                });
            });
            self.dlg.shortcuts &= open;
        }
        if let Some(url) = self.pending_link.clone() {
            egui::Modal::new(egui::Id::unique("open_link")).show(ctx, |ui| {
                ui.heading("Open link?");
                ui.label("This drawing wants to open:");
                ui.label(RichText::new(&url).monospace());
                ui.horizontal(|ui| {
                    if ui.button("Open").clicked() {
                        ctx.open_url(egui::OpenUrl::new_tab(url.clone()));
                        self.pending_link = None;
                    }
                    if ui.button("Cancel").clicked() {
                        self.pending_link = None;
                    }
                });
            });
        }
        if self.dlg.confirm_close || self.dlg.confirm_new {
            let closing = self.dlg.confirm_close;
            egui::Modal::new(egui::Id::unique("confirm")).show(ctx, |ui| {
                ui.heading("Save changes?");
                ui.label("This drawing has unsaved changes.");
                ui.horizontal(|ui| {
                    if ui.button("Save").clicked() && self.save() {
                        self.finish_confirm(ctx, closing);
                    }
                    if ui.button("Don't save").clicked() {
                        self.dirty = false;
                        self.finish_confirm(ctx, closing);
                    }
                    if ui.button("Cancel").clicked() {
                        self.dlg.confirm_close = false;
                        self.dlg.confirm_new = false;
                    }
                });
            });
        }
    }

    fn finish_confirm(&mut self, ctx: &egui::Context, closing: bool) {
        self.dlg.confirm_close = false;
        self.dlg.confirm_new = false;
        if closing {
            self.allow_close = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        } else {
            self.new_doc();
        }
    }
}

/// Toolbar button with a painted icon (no reliance on font glyph coverage).
fn tool_button(ui: &mut egui::Ui, selected: bool, t: Tool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(26.0, 24.0), Sense::click());
    let v = ui.visuals();
    let bg = if selected { v.selection.bg_fill } else if resp.hovered() { v.widgets.hovered.bg_fill } else { Color32::TRANSPARENT };
    let fg = if selected { v.selection.stroke.color } else { v.text_color() };
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(4), bg);
    let c = rect.center();
    let st = Stroke::new(1.5, fg);
    match t {
        Tool::Pointer => {
            let pts = vec![c + Vec2::new(-5.0, -8.0), c + Vec2::new(5.0, 2.0), c + Vec2::new(0.5, 2.5), c + Vec2::new(3.0, 8.0), c + Vec2::new(0.5, 9.0), c + Vec2::new(-2.0, 3.5), c + Vec2::new(-5.0, 6.0)];
            p.add(egui::Shape::closed_line(pts, st));
        }
        Tool::Connector => {
            p.rect_stroke(Rect::from_center_size(c + Vec2::new(-6.0, -5.0), Vec2::new(6.0, 5.0)), CornerRadius::ZERO, st, egui::StrokeKind::Middle);
            p.rect_stroke(Rect::from_center_size(c + Vec2::new(6.0, 6.0), Vec2::new(6.0, 5.0)), CornerRadius::ZERO, st, egui::StrokeKind::Middle);
            p.add(egui::Shape::line(vec![c + Vec2::new(-3.0, -5.0), c + Vec2::new(1.0, -5.0), c + Vec2::new(1.0, 6.0), c + Vec2::new(3.0, 6.0)], st));
        }
        Tool::Text => {
            p.text(c, egui::Align2::CENTER_CENTER, "A", egui::FontId::proportional(16.0), fg);
        }
        Tool::Rect => {
            p.rect_stroke(Rect::from_center_size(c, Vec2::new(16.0, 11.0)), CornerRadius::ZERO, st, egui::StrokeKind::Middle);
        }
        Tool::Ellipse => {
            p.add(egui::Shape::ellipse_stroke(c, Vec2::new(8.0, 6.0), st));
        }
        Tool::Line => {
            p.line_segment([c + Vec2::new(-7.0, 7.0), c + Vec2::new(7.0, -7.0)], st);
        }
        Tool::Pencil => {
            let pts: Vec<Pos2> = (0..=12).map(|i| {
                let x = -8.0 + i as f32 * 16.0 / 12.0;
                c + Vec2::new(x, (x * 0.6).sin() * 4.0)
            }).collect();
            p.add(egui::Shape::line(pts, st));
        }
    }
    resp
}

fn brush_button(ui: &mut egui::Ui, selected: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(26.0, 24.0), Sense::click());
    let v = ui.visuals();
    let bg = if selected { v.selection.bg_fill } else if resp.hovered() { v.widgets.hovered.bg_fill } else { Color32::TRANSPARENT };
    let fg = if selected { v.selection.stroke.color } else { v.text_color() };
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(4), bg);
    let c = rect.center();
    p.rect_filled(Rect::from_min_size(c + Vec2::new(-7.0, -8.0), Vec2::new(14.0, 6.0)), CornerRadius::same(1), fg);
    p.line_segment([c + Vec2::new(6.0, -5.0), c + Vec2::new(8.0, -5.0)], Stroke::new(1.5, fg));
    p.line_segment([c + Vec2::new(8.0, -5.0), c + Vec2::new(8.0, 0.0)], Stroke::new(1.5, fg));
    p.line_segment([c + Vec2::new(8.0, 0.0), c + Vec2::new(0.0, 0.0)], Stroke::new(1.5, fg));
    p.rect_filled(Rect::from_min_size(c + Vec2::new(-1.5, 0.0), Vec2::new(3.0, 9.0)), CornerRadius::same(1), fg);
    resp
}
