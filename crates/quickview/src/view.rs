use crate::app::{Message, QuickView};
use crate::ui_icons::{IconTone, UiIcon, icon};
use crate::ui_theme::{self, Palette};
use crate::viewport::{ImageViewport, histogram_view};
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{
    button, column, container, mouse_area, row, rule, scrollable, space, stack, text,
};
use iced::{Alignment, Element, Length, Padding, Theme};
use quickview_core::AspectPreset;

const fn pad4(top: f32, right: f32, bottom: f32, left: f32) -> Padding {
    Padding {
        top,
        right,
        bottom,
        left,
    }
}

pub fn view_app(app: &QuickView) -> Element<'_, Message> {
    let header = view_header(app);
    let stage = view_stage(app);

    let main_body: Element<'_, Message> = if app.config.info_sidebar_open && !app.fullscreen {
        row![
            stage,
            rule::vertical(1).style(ui_theme::hairline_rule),
            view_inspector_sidebar(app),
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    } else {
        stage
    };

    let base: Element<'_, Message> = if app.fullscreen {
        main_body
    } else {
        column![
            header,
            rule::horizontal(1).style(ui_theme::hairline_rule),
            main_body,
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    };

    if app.main_menu_open || app.zoom_menu_open {
        let backdrop = mouse_area(space().width(Length::Fill).height(Length::Fill))
            .on_press(Message::DismissMenus);
        let overlay: Element<'_, Message> = if app.main_menu_open {
            container(view_main_menu(app))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Horizontal::Right)
                .align_y(Vertical::Top)
                .padding([52, 12])
                .into()
        } else {
            container(view_zoom_menu(app))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Horizontal::Right)
                .align_y(Vertical::Bottom)
                .padding(iced::Padding {
                    top: 0.0,
                    right: if app.config.info_sidebar_open && !app.fullscreen {
                        304.0
                    } else {
                        20.0
                    },
                    bottom: 66.0,
                    left: 0.0,
                })
                .into()
        };
        stack![base, backdrop, overlay]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    } else {
        base
    }
}

fn view_header(app: &QuickView) -> Element<'_, Message> {
    let fs_btn = button(icon(
        if app.fullscreen {
            UiIcon::ExitFullscreen
        } else {
            UiIcon::Fullscreen
        },
        16.0,
        IconTone::Primary,
    ))
    .padding([7, 8])
    .style(|t, s| ui_theme::icon_btn(t, s, false))
    .on_press(Message::ToggleFullscreen);

    let title_str = match &app.metadata {
        Some(m) => {
            let dirty = if app.has_unsaved_edits { "• " } else { "" };
            format!("{dirty}{}", m.file_name)
        }
        None => "QuickView".to_string(),
    };

    let counter: Element<'_, Message> = if app.playlist.len() > 1 {
        text(format!(
            "{} / {}",
            app.playlist.index + 1,
            app.playlist.len()
        ))
        .size(11.5)
        .style(|t: &Theme| text::Style {
            color: Some(Palette::from_theme(t).text_muted),
        })
        .into()
    } else {
        space().width(Length::Fixed(0.0)).into()
    };

    let center_title = row![text(title_str).size(13.5), counter]
        .spacing(8)
        .align_y(Alignment::Center);

    let mut right_controls = row![].spacing(4).align_y(Alignment::Center);

    if app.current.is_some() {
        if app.has_unsaved_edits {
            right_controls = right_controls.push(
                button(
                    row![
                        icon(UiIcon::Save, 14.0, IconTone::OnAccent),
                        text("Save").size(12.5),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding([6, 11])
                .style(ui_theme::primary_btn)
                .on_press(Message::SaveOverwrite),
            );
        }

        right_controls = right_controls
            .push(
                button(icon(UiIcon::Crop, 16.0, IconTone::Primary))
                    .padding([7, 8])
                    .style(move |t, s| ui_theme::icon_btn(t, s, app.crop_mode))
                    .on_press(Message::ToggleCropMode),
            )
            .push(
                button(icon(UiIcon::RotateRight, 16.0, IconTone::Primary))
                    .padding([7, 8])
                    .style(|t, s| ui_theme::icon_btn(t, s, false))
                    .on_press(Message::RotateCw),
            )
            .push(
                button(icon(UiIcon::Info, 16.0, IconTone::Primary))
                    .padding([7, 8])
                    .style(move |t, s| ui_theme::icon_btn(t, s, app.config.info_sidebar_open))
                    .on_press(Message::ToggleInfoSidebar),
            );
    }

    right_controls = right_controls.push(
        button(icon(UiIcon::Menu, 16.0, IconTone::Primary))
            .padding([7, 8])
            .style(move |t, s| ui_theme::icon_btn(t, s, app.main_menu_open))
            .on_press(Message::ToggleMainMenu),
    );

    let bar = row![
        container(fs_btn)
            .width(Length::FillPortion(1))
            .align_x(Horizontal::Left),
        container(center_title)
            .width(Length::FillPortion(2))
            .align_x(Horizontal::Center),
        container(right_controls)
            .width(Length::FillPortion(1))
            .align_x(Horizontal::Right),
    ]
    .align_y(Alignment::Center)
    .width(Length::Fill);

    container(bar)
        .width(Length::Fill)
        .height(Length::Fixed(46.0))
        .padding([0, 12])
        .align_y(Vertical::Center)
        .style(ui_theme::header_bar)
        .into()
}

fn view_stage(app: &QuickView) -> Element<'_, Message> {
    let canvas_area: Element<'_, Message> = if let Some(err) = &app.error {
        container(
            column![
                text("Could not display image").size(16),
                text(err).size(12.5).style(|t: &Theme| text::Style {
                    color: Some(Palette::from_theme(t).text_secondary),
                }),
                button(text("Open Another Image").size(13))
                    .padding([8, 16])
                    .style(ui_theme::primary_btn)
                    .on_press(Message::OpenFileDialog),
            ]
            .spacing(12)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(ui_theme::canvas_surface)
        .into()
    } else if let Some((handle, w, h)) = app.display_frames.get(app.frame_index) {
        let crop_opt = app.crop_mode.then_some((app.crop_rect, app.crop_aspect));
        let vp: Element<'_, Message> = ImageViewport::new(
            handle.clone(),
            *w,
            *h,
            app.viewport,
            app.config.show_checkerboard,
            crop_opt,
            Message::Viewport,
        )
        .into();

        container(vp)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(ui_theme::canvas_surface)
            .into()
    } else if app.loading {
        container(
            text("Loading image...")
                .size(13.5)
                .style(|t: &Theme| text::Style {
                    color: Some(Palette::from_theme(t).text_muted),
                }),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(ui_theme::canvas_surface)
        .into()
    } else {
        container(
            column![
                text("QuickView").size(24),
                text("Drop an image here or open a file to begin")
                    .size(13.5)
                    .style(|t: &Theme| text::Style {
                        color: Some(Palette::from_theme(t).text_secondary),
                    }),
                button(
                    row![
                        icon(UiIcon::Open, 15.0, IconTone::OnAccent),
                        text("Open Image").size(13.5),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .padding([9, 18])
                .style(ui_theme::primary_btn)
                .on_press(Message::OpenFileDialog),
            ]
            .spacing(12)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(ui_theme::canvas_surface)
        .into()
    };

    let mut layers = stack![canvas_area];

    // Floating status toast (top-center) with Undo Trash button when applicable
    if let Some(notice) = &app.status_notice {
        let mut toast_row = row![text(notice).size(12.5)]
            .spacing(10)
            .align_y(Alignment::Center);
        if app.last_trashed.is_some() && notice.contains("Trash") {
            toast_row = toast_row.push(
                button(
                    row![
                        icon(UiIcon::Undo, 13.0, IconTone::OnAccent),
                        text("Undo").size(12),
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                )
                .padding([4, 10])
                .style(ui_theme::primary_btn)
                .on_press(Message::UndoTrash),
            );
        }
        layers = layers.push(
            container(
                container(toast_row)
                    .padding([8, 14])
                    .style(ui_theme::floating_pill),
            )
            .width(Length::Fill)
            .align_x(Horizontal::Center)
            .padding([14, 0]),
        );
    }

    // Bottom floating controls
    if app.current.is_some() {
        if app.crop_mode {
            layers = layers.push(
                container(view_crop_toolbar(app))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Horizontal::Center)
                    .align_y(Vertical::Bottom)
                    .padding(pad4(0.0, 16.0, 16.0, 16.0)),
            );
        } else {
            // Left floating pill: Previous / Next (< >) matching Loupe screenshot
            if app.playlist.len() > 1 {
                let nav_pill = container(
                    row![
                        button(icon(UiIcon::ChevronLeft, 17.0, IconTone::Primary))
                            .padding([8, 12])
                            .style(|t, s| ui_theme::icon_btn(t, s, false))
                            .on_press(Message::PrevImage),
                        button(icon(UiIcon::ChevronRight, 17.0, IconTone::Primary))
                            .padding([8, 12])
                            .style(|t, s| ui_theme::icon_btn(t, s, false))
                            .on_press(Message::NextImage),
                    ]
                    .spacing(2)
                    .align_y(Alignment::Center),
                )
                .padding(3)
                .style(ui_theme::floating_pill);

                layers = layers.push(
                    container(nav_pill)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .align_x(Horizontal::Left)
                        .align_y(Vertical::Bottom)
                        .padding(pad4(0.0, 0.0, 16.0, 16.0)),
                );
            }

            // Center floating pill for animated GIF / WebP playback controls
            if let Some(img) = &app.current
                && img.is_animated()
            {
                let anim_pill = container(
                    row![
                        button(icon(
                            if app.animation_playing {
                                UiIcon::Pause
                            } else {
                                UiIcon::Play
                            },
                            14.0,
                            IconTone::Primary,
                        ))
                        .padding([7, 10])
                        .style(|t, s| ui_theme::icon_btn(t, s, false))
                        .on_press(Message::ToggleAnimationPlay),
                        text(format!("{}/{}", app.frame_index + 1, img.frames.len()))
                            .size(12)
                            .style(|t: &Theme| text::Style {
                                color: Some(Palette::from_theme(t).text_secondary),
                            }),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                )
                .padding(pad4(3.0, 10.0, 3.0, 4.0))
                .style(ui_theme::floating_pill);

                layers = layers.push(
                    container(anim_pill)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .align_x(Horizontal::Center)
                        .align_y(Vertical::Bottom)
                        .padding(pad4(0.0, 0.0, 16.0, 0.0)),
                );
            }

            // Right floating pill: Zoom Out / Zoom % / Zoom In
            let zoom_label = format!("{}% ▾", app.current_zoom_percent());
            let zoom_pill = container(
                row![
                    button(icon(UiIcon::ZoomOut, 15.0, IconTone::Primary))
                        .padding([8, 9])
                        .style(|t, s| ui_theme::icon_btn(t, s, false))
                        .on_press(Message::ZoomOut),
                    button(text(zoom_label).size(12.5))
                        .padding([7, 9])
                        .style(move |t, s| ui_theme::icon_btn(t, s, app.zoom_menu_open))
                        .on_press(Message::ToggleZoomMenu),
                    button(icon(UiIcon::ZoomIn, 15.0, IconTone::Primary))
                        .padding([8, 9])
                        .style(|t, s| ui_theme::icon_btn(t, s, false))
                        .on_press(Message::ZoomIn),
                ]
                .spacing(2)
                .align_y(Alignment::Center),
            )
            .padding(3)
            .style(ui_theme::floating_pill);

            layers = layers.push(
                container(zoom_pill)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(Horizontal::Right)
                    .align_y(Vertical::Bottom)
                    .padding(pad4(0.0, 16.0, 16.0, 0.0)),
            );
        }
    }

    layers.width(Length::Fill).height(Length::Fill).into()
}

fn view_crop_toolbar(app: &QuickView) -> Element<'_, Message> {
    let (w, h) = app.current_dimensions();
    let (_, _, cw, ch) = app.crop_rect.to_pixels(w, h);

    let mut aspects = row![].spacing(4).align_y(Alignment::Center);
    for &preset in AspectPreset::ALL {
        let active = app.crop_aspect == preset;
        aspects = aspects.push(
            button(text(preset.label()).size(12))
                .padding([5, 9])
                .style(move |t, s| ui_theme::pill_action_btn(t, s, active))
                .on_press(Message::SetCropAspect(preset)),
        );
    }

    let sep =
        || container(rule::vertical(1).style(ui_theme::hairline_rule)).height(Length::Fixed(18.0));

    let bar = row![
        text(format!("{cw} × {ch} px")).size(12).style(|t: &Theme| {
            text::Style {
                color: Some(Palette::from_theme(t).text_secondary),
            }
        }),
        sep(),
        aspects,
        sep(),
        button(icon(UiIcon::RotateLeft, 15.0, IconTone::Primary))
            .padding([6, 7])
            .style(|t, s| ui_theme::icon_btn(t, s, false))
            .on_press(Message::RotateCcw),
        button(icon(UiIcon::RotateRight, 15.0, IconTone::Primary))
            .padding([6, 7])
            .style(|t, s| ui_theme::icon_btn(t, s, false))
            .on_press(Message::RotateCw),
        button(icon(UiIcon::FlipH, 15.0, IconTone::Primary))
            .padding([6, 7])
            .style(|t, s| ui_theme::icon_btn(t, s, false))
            .on_press(Message::FlipH),
        button(icon(UiIcon::FlipV, 15.0, IconTone::Primary))
            .padding([6, 7])
            .style(|t, s| ui_theme::icon_btn(t, s, false))
            .on_press(Message::FlipV),
        sep(),
        button(
            row![
                icon(UiIcon::Close, 14.0, IconTone::Secondary),
                text("Cancel").size(12),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([6, 10])
        .style(|t, s| ui_theme::icon_btn(t, s, false))
        .on_press(Message::ToggleCropMode),
        button(
            row![
                icon(UiIcon::Check, 14.0, IconTone::OnAccent),
                text("Apply Crop").size(12),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
        )
        .padding([6, 12])
        .style(ui_theme::primary_btn)
        .on_press(Message::ApplyCropInMemory),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    container(bar)
        .padding([7, 12])
        .style(ui_theme::floating_pill)
        .into()
}

fn view_inspector_sidebar(app: &QuickView) -> Element<'_, Message> {
    let mut cards = column![].spacing(10).width(Length::Fill);

    if let Some(meta) = &app.metadata {
        // 1. Folder card with quick "Open in File Manager" button
        let folder_card = container(
            row![
                column![
                    text("Folder").size(11).style(|t: &Theme| text::Style {
                        color: Some(Palette::from_theme(t).text_muted),
                    }),
                    text(&meta.folder_name).size(13.5),
                ]
                .spacing(2)
                .width(Length::Fill),
                button(icon(UiIcon::Folder, 16.0, IconTone::Primary))
                    .padding([7, 8])
                    .style(|t, s| ui_theme::icon_btn(t, s, false))
                    .on_press(Message::ShowInFolder),
            ]
            .align_y(Alignment::Center),
        )
        .padding([10, 13])
        .width(Length::Fill)
        .style(ui_theme::inspector_card);
        cards = cards.push(folder_card);

        // 2. Image Size / Format / File Size card
        let (w, h) = app.current_dimensions();
        let format_label = app
            .current
            .as_ref()
            .map(|c| c.format_label.as_str())
            .unwrap_or(meta.format.as_str());
        let mp = (w as f64 * h as f64) / 1_000_000.0;
        let dim_str = if mp >= 0.1 {
            format!("{w} × {h}  ({mp:.1} MP)")
        } else {
            format!("{w} × {h}")
        };

        let details_card = container(
            column![
                info_field("Image Size", dim_str),
                rule::horizontal(1).style(ui_theme::hairline_rule),
                info_field("Image Format", format_label.to_string()),
                rule::horizontal(1).style(ui_theme::hairline_rule),
                info_field("File Size", meta.file_size_human.clone()),
            ]
            .spacing(8)
            .width(Length::Fill),
        )
        .padding([10, 13])
        .width(Length::Fill)
        .style(ui_theme::inspector_card);
        cards = cards.push(details_card);

        // 3. Live RGB + Luminance Histogram card
        if app.config.show_histogram
            && let Some(img) = &app.current
        {
            let hist_card = container(
                column![
                    text("Histogram").size(11).style(|t: &Theme| text::Style {
                        color: Some(Palette::from_theme(t).text_muted),
                    }),
                    histogram_view(&img.histogram),
                ]
                .spacing(6)
                .width(Length::Fill),
            )
            .padding([10, 13])
            .width(Length::Fill)
            .style(ui_theme::inspector_card);
            cards = cards.push(hist_card);
        }

        // 4. Originally Created / EXIF card
        if !meta.exif.is_empty() {
            let mut exif_rows: Vec<Element<'_, Message>> = Vec::new();
            if let Some(v) = &meta.exif.originally_created {
                exif_rows.push(info_field("Originally Created", v.clone()));
            }
            if let Some(v) = &meta.exif.camera {
                exif_rows.push(info_field("Camera", v.clone()));
            }
            if let Some(v) = &meta.exif.lens {
                exif_rows.push(info_field("Lens", v.clone()));
            }
            let exposure: Vec<&str> = [
                meta.exif.focal_length.as_deref(),
                meta.exif.aperture.as_deref(),
                meta.exif.shutter_speed.as_deref(),
                meta.exif.iso.as_deref(),
            ]
            .into_iter()
            .flatten()
            .collect();
            if !exposure.is_empty() {
                exif_rows.push(info_field("Exposure", exposure.join("  •  ")));
            }
            if let Some(gps) = &meta.exif.gps {
                let gps_copy = gps.clone();
                exif_rows.push(
                    row![
                        info_field("GPS Coordinates", gps.clone()),
                        button(icon(UiIcon::Copy, 14.0, IconTone::Secondary))
                            .padding([6, 7])
                            .style(|t, s| ui_theme::icon_btn(t, s, false))
                            .on_press(Message::CopyText(gps_copy)),
                    ]
                    .align_y(Alignment::Center)
                    .into(),
                );
            }

            let mut exif_col = column![].spacing(8).width(Length::Fill);
            for (idx, item) in exif_rows.into_iter().enumerate() {
                if idx > 0 {
                    exif_col = exif_col.push(rule::horizontal(1).style(ui_theme::hairline_rule));
                }
                exif_col = exif_col.push(item);
            }
            cards = cards.push(
                container(exif_col)
                    .padding([10, 13])
                    .width(Length::Fill)
                    .style(ui_theme::inspector_card),
            );
        }

        // 5. File timestamps card
        let mut ts_col = column![].spacing(8).width(Length::Fill);
        let mut has_ts = false;
        if let Some(created) = &meta.created {
            ts_col = ts_col.push(info_field("File Created", created.clone()));
            has_ts = true;
        }
        if let Some(modified) = &meta.modified {
            if has_ts {
                ts_col = ts_col.push(rule::horizontal(1).style(ui_theme::hairline_rule));
            }
            ts_col = ts_col.push(info_field("File Modified", modified.clone()));
            has_ts = true;
        }
        if has_ts {
            cards = cards.push(
                container(ts_col)
                    .padding([10, 13])
                    .width(Length::Fill)
                    .style(ui_theme::inspector_card),
            );
        }
    }

    container(scrollable(cards).height(Length::Fill).width(Length::Fill))
        .width(Length::Fixed(288.0))
        .height(Length::Fill)
        .padding([12, 12])
        .style(ui_theme::sidebar_surface)
        .into()
}

fn info_field<'a>(label: &'static str, value: String) -> Element<'a, Message> {
    column![
        text(label).size(11).style(|t: &Theme| text::Style {
            color: Some(Palette::from_theme(t).text_muted),
        }),
        text(value).size(13),
    ]
    .spacing(2)
    .width(Length::Fill)
    .into()
}

fn view_main_menu(app: &QuickView) -> Element<'_, Message> {
    let mut items = column![menu_item(
        UiIcon::Open,
        "Open Image...",
        "Ctrl+O",
        false,
        Message::OpenFileDialog
    ),]
    .spacing(2)
    .width(Length::Fixed(236.0));

    if app.current.is_some() {
        items = items
            .push(menu_item(
                UiIcon::Save,
                "Save",
                "Ctrl+S",
                false,
                Message::SaveOverwrite,
            ))
            .push(menu_item(
                UiIcon::Save,
                "Save As...",
                "Ctrl+Shift+S",
                false,
                Message::SaveAsDialog,
            ))
            .push(rule::horizontal(1).style(ui_theme::hairline_rule))
            .push(menu_item(
                UiIcon::Copy,
                "Copy Image",
                "Ctrl+C",
                false,
                Message::CopyImage,
            ))
            .push(menu_item(
                UiIcon::Copy,
                "Copy File Path",
                "",
                false,
                Message::CopyPath,
            ))
            .push(menu_item(
                UiIcon::Folder,
                "Show in Folder",
                "",
                false,
                Message::ShowInFolder,
            ))
            .push(menu_item(
                UiIcon::Wallpaper,
                "Set as Wallpaper",
                "",
                false,
                Message::SetWallpaper,
            ))
            .push(rule::horizontal(1).style(ui_theme::hairline_rule))
            .push(menu_item(
                UiIcon::RotateLeft,
                "Rotate Left",
                "[",
                false,
                Message::RotateCcw,
            ))
            .push(menu_item(
                UiIcon::FlipH,
                "Flip Horizontal",
                "H",
                false,
                Message::FlipH,
            ))
            .push(menu_item(
                UiIcon::FlipV,
                "Flip Vertical",
                "V",
                false,
                Message::FlipV,
            ));

        if app.has_unsaved_edits {
            items = items.push(menu_item(
                UiIcon::Undo,
                "Reset Edits",
                "",
                false,
                Message::ResetEdits,
            ));
        }

        items = items.push(rule::horizontal(1).style(ui_theme::hairline_rule));
    }

    items = items
        .push(menu_item(
            UiIcon::Checkerboard,
            if app.config.show_checkerboard {
                "Hide Checkerboard"
            } else {
                "Show Checkerboard"
            },
            "T",
            false,
            Message::ToggleCheckerboard,
        ))
        .push(menu_item(
            if app.dark_mode {
                UiIcon::Sun
            } else {
                UiIcon::Moon
            },
            if app.dark_mode {
                "Light Theme"
            } else {
                "Dark Theme"
            },
            "",
            false,
            Message::ToggleTheme,
        ));

    if app.playlist.len() > 1 {
        items = items.push(menu_item(
            if app.slideshow_active {
                UiIcon::Pause
            } else {
                UiIcon::Play
            },
            if app.slideshow_active {
                "Stop Slideshow"
            } else {
                "Start Slideshow"
            },
            "F5",
            false,
            Message::ToggleSlideshow,
        ));
    }

    if app.current.is_some() {
        items = items
            .push(rule::horizontal(1).style(ui_theme::hairline_rule))
            .push(menu_item(
                UiIcon::Trash,
                "Move to Trash",
                "Del",
                true,
                Message::MoveToTrash,
            ));
    }

    container(items)
        .padding(6)
        .style(ui_theme::popover_menu)
        .into()
}

fn view_zoom_menu(app: &QuickView) -> Element<'_, Message> {
    let items = column![
        menu_item(
            UiIcon::Fullscreen,
            "Fit to Window",
            "0",
            false,
            Message::ZoomFit
        ),
        menu_item(
            UiIcon::ZoomIn,
            "Actual Size (100%)",
            "1",
            false,
            Message::ZoomActual
        ),
        menu_item(UiIcon::ZoomIn, "Zoom In", "+", false, Message::ZoomIn),
        menu_item(UiIcon::ZoomOut, "Zoom Out", "-", false, Message::ZoomOut),
    ]
    .spacing(2)
    .width(Length::Fixed(196.0));
    let _ = app;
    container(items)
        .padding(6)
        .style(ui_theme::popover_menu)
        .into()
}

fn menu_item<'a>(
    ic: UiIcon,
    label: &'static str,
    shortcut: &'static str,
    destructive: bool,
    msg: Message,
) -> Element<'a, Message> {
    let tone = if destructive {
        IconTone::Danger
    } else {
        IconTone::Secondary
    };
    let mut r = row![icon(ic, 15.0, tone), text(label).size(12.5)]
        .spacing(10)
        .align_y(Alignment::Center)
        .width(Length::Fill);

    if !shortcut.is_empty() {
        r = r
            .push(space::horizontal())
            .push(text(shortcut).size(11).style(|t: &Theme| text::Style {
                color: Some(Palette::from_theme(t).text_muted),
            }));
    }

    button(r)
        .width(Length::Fill)
        .padding([7, 10])
        .style(move |t, s| ui_theme::menu_row_btn(t, s, destructive))
        .on_press(msg)
        .into()
}
