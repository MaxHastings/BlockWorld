mod game;
mod render;
mod terrain;
mod viewpoint;
mod voxel_stream;
mod world;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use game::Game;
use render::Renderer;
use viewpoint::Viewpoint;
use winit::dpi::LogicalSize;
use winit::event::{DeviceEvent, ElementState, Event, MouseButton, WindowEvent};
use winit::event_loop::{ControlFlow, EventLoop};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::window::{CursorGrabMode, Fullscreen, Window};
use world::World;

fn main() {
    if let Err(error) = run() {
        eprintln!("BlockWorld: {error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let mut windowed = false;
    let mut profile = false;
    let mut seed = None;
    let mut viewpoint = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--windowed" => windowed = true,
            "--profile" => profile = true,
            "--seed" => {
                seed = Some(
                    args.next()
                        .ok_or("--seed needs a number")?
                        .parse::<u32>()
                        .map_err(|_| "--seed needs a u32 number")?,
                );
            }
            "--viewpoint" => {
                viewpoint = Some(PathBuf::from(
                    args.next().ok_or("--viewpoint needs a file")?,
                ))
            }
            _ => return Err(format!("Unknown option: {arg}")),
        }
    }
    let viewpoint_path = viewpoint
        .clone()
        .unwrap_or_else(|| PathBuf::from("viewpoint.bwv"));
    let world_path = PathBuf::from("world.bwv");
    let mut game = seed.map_or_else(Game::new, Game::with_seed);
    if seed.is_none() {
        match World::load(&world_path) {
            Ok(Some(world)) => game.restore_world(world.seed, world.edits),
            Ok(None) => {}
            Err(error) => eprintln!("World file ignored: {error}"),
        }
    } else if let Some(seed) = seed {
        if let Err(error) = World::rotate_aside(&world_path, seed) {
            // --seed runs a world other than the persisted one, whose file would
            // be overwritten on quit; preserve it now (crash safety).
            eprintln!("{error}");
        }
    }
    if let Some(path) = &viewpoint {
        if path.exists() {
            let loaded = Viewpoint::load(path)?;
            if loaded.target_seed(seed) != game.terrain.seed() {
                // The viewpoint switches the seed and clears the loaded world's
                // edits; back that world up before it is displaced.
                if let Err(error) = World::from_game(&game).save_backup(&world_path) {
                    eprintln!("{error}");
                }
            }
            loaded.apply(&mut game, seed);
        } else {
            eprintln!("New viewpoint file: {} (press F5 to save)", path.display());
        }
    }
    let event_loop = EventLoop::new().map_err(|e| e.to_string())?;
    let mut attributes = Window::default_attributes()
        .with_title("BlockWorld")
        .with_inner_size(LogicalSize::new(1280, 800));
    if !windowed {
        attributes = attributes.with_fullscreen(Some(Fullscreen::Borderless(None)));
    }
    #[allow(deprecated)]
    let window = Arc::new(
        event_loop
            .create_window(attributes)
            .map_err(|e| e.to_string())?,
    );
    grab_cursor(&window);
    let mut renderer = pollster::block_on(Renderer::new(window.clone(), profile))?;
    let mut focused = true;
    let mut last_frame = Instant::now();
    let mut last_title = Instant::now();
    let mut frames = 0_u32;

    #[allow(deprecated)]
    event_loop
        .run(move |event, event_loop| {
            event_loop.set_control_flow(ControlFlow::Poll);
            match event {
                Event::DeviceEvent {
                    event: DeviceEvent::MouseMotion { delta },
                    ..
                } if focused => {
                    game.mouse_motion(delta.0, delta.1);
                }
                Event::WindowEvent { event, window_id } if window_id == window.id() => {
                    match event {
                        WindowEvent::CloseRequested => {
                            save_world(&game, &world_path);
                            event_loop.exit();
                        }
                        WindowEvent::Focused(is_focused) => {
                            focused = is_focused;
                            if focused {
                                grab_cursor(&window);
                            } else {
                                game.keys.clear();
                            }
                        }
                        WindowEvent::Resized(size) => renderer.resize(size.width, size.height),
                        WindowEvent::KeyboardInput { event, .. } => {
                            if let PhysicalKey::Code(key) = event.physical_key {
                                if event.state == ElementState::Pressed {
                                    if key == KeyCode::Escape {
                                        save_world(&game, &world_path);
                                        event_loop.exit();
                                    }
                                    if !event.repeat {
                                        match key {
                                            KeyCode::F5 => {
                                                if let Err(error) = Viewpoint::from_game(&game)
                                                    .save(&viewpoint_path)
                                                {
                                                    eprintln!("{error}");
                                                } else {
                                                    eprintln!(
                                                        "Saved viewpoint to {}",
                                                        viewpoint_path.display()
                                                    );
                                                }
                                            }
                                            KeyCode::F9 => {
                                                match Viewpoint::load(&viewpoint_path) {
                                                    Ok(viewpoint) => {
                                                        if viewpoint.target_seed(seed)
                                                            != game.terrain.seed()
                                                        {
                                                            // Seed switch: back up the live
                                                            // world before its edits are cleared.
                                                            if let Err(error) =
                                                                World::from_game(&game)
                                                                    .save_backup(&world_path)
                                                            {
                                                                eprintln!("{error}");
                                                            }
                                                        }
                                                        viewpoint.apply(&mut game, seed);
                                                    }
                                                    Err(error) => eprintln!("{error}"),
                                                }
                                            }
                                            KeyCode::KeyR => {
                                                // Regeneration replaces the live world; back it
                                                // up first so the old seed and edits survive.
                                                if let Err(error) =
                                                    World::from_game(&game).save_backup(&world_path)
                                                {
                                                    eprintln!("{error}");
                                                }
                                                game.key_pressed(key);
                                            }
                                            _ => game.key_pressed(key),
                                        }
                                    }
                                    game.keys.insert(key);
                                } else {
                                    game.keys.remove(&key);
                                }
                            }
                        }
                        WindowEvent::MouseInput { state, button, .. } => {
                            if focused && state == ElementState::Pressed {
                                match button {
                                    MouseButton::Left => {
                                        // Break block
                                        if let Some((block_pos, _normal)) = game.raycast(5.0) {
                                            let bx = block_pos.x as i32;
                                            let by = block_pos.y as i32;
                                            let bz = block_pos.z as i32;

                                            // Remove the voxel, except the unbreakable bedrock floor.
                                            use crate::terrain::voxels::{is_bedrock, AIR};
                                            let current = game.terrain.voxel_at(bx, by, bz);
                                            if !is_bedrock(current) {
                                                game.terrain.set_voxel(bx, by, bz, AIR);
                                                // Light the particles from the voxel light field at
                                                // the break position: dark underground, full at the
                                                // surface, lit near a torch (Step 5.1 / finding d).
                                                let light =
                                                    game.terrain.light_probe(bx, by, bz) as u32;
                                                renderer.spawn_break_particles(
                                                    bx,
                                                    by,
                                                    bz,
                                                    current as u32,
                                                    light,
                                                );

                                                mark_edited_chunks(&mut renderer, bx, bz);
                                            }
                                        }
                                    }
                                    MouseButton::Right => {
                                        // Place block
                                        if let Some((block_pos, normal)) = game.raycast(5.0) {
                                            let bx = (block_pos.x + normal.x) as i32;
                                            let by = (block_pos.y + normal.y) as i32;
                                            let bz = (block_pos.z + normal.z) as i32;

                                            // Skip bedrock targets and the player's own column
                                            // so placement cannot overwrite the floor or entomb.
                                            if game.can_place_at(bx, by, bz) {
                                                game.terrain.set_voxel(
                                                    bx,
                                                    by,
                                                    bz,
                                                    game.selected_material as u8,
                                                );

                                                mark_edited_chunks(&mut renderer, bx, bz);
                                            }
                                        }
                                    }
                                    _ => {}
                                }
                            }
                        }
                        WindowEvent::RedrawRequested => {
                            let now = Instant::now();
                            let dt = now.duration_since(last_frame).as_secs_f32();
                            last_frame = now;
                            game.update(dt);

                            // Update block highlight based on raycast
                            let hit = game.raycast(5.0);
                            game.highlight.update(hit);

                            renderer.update_chunks(&game.terrain, game.position.x, game.position.z);
                            match renderer.draw(&game) {
                                Ok(()) => {}
                                Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                                    let size = window.inner_size();
                                    renderer.resize(size.width, size.height);
                                }
                                Err(wgpu::SurfaceError::OutOfMemory) => event_loop.exit(),
                                Err(wgpu::SurfaceError::Timeout | wgpu::SurfaceError::Other) => {}
                            }
                            frames += 1;
                            if now.duration_since(last_title) >= Duration::from_secs(1) {
                                let elapsed = now.duration_since(last_title).as_secs_f32();
                                let mode = if game.walking {
                                    "Walk (G to fly)"
                                } else {
                                    "Flight (G to walk)"
                                };
                                let clock = if game.time_paused {
                                    " | Sun paused"
                                } else {
                                    ""
                                };
                                window.set_title(&format!(
                                    "BlockWorld | seed {} | {mode}{clock} | {:.0} FPS | {}, {}, {}",
                                    game.terrain.seed(),
                                    frames as f32 / elapsed,
                                    game.position.x.round() as i32,
                                    game.position.y.round() as i32,
                                    game.position.z.round() as i32,
                                ));
                                frames = 0;
                                last_title = now;
                            }
                        }
                        _ => {}
                    }
                }
                Event::AboutToWait => window.request_redraw(),
                _ => {}
            }
        })
        .map_err(|e| e.to_string())
}

/// Mark the edited chunk dirty, plus any neighbour whose culled border faces
/// change when the edit sits on a chunk boundary.
fn mark_edited_chunks(renderer: &mut Renderer, bx: i32, bz: i32) {
    let (cx, cz) = crate::terrain::blocks::world_to_chunk_public(bx, bz);
    renderer.mark_chunk_dirty(cx, cz);
    let local_x = bx.rem_euclid(crate::terrain::CHUNK_SIZE);
    let local_z = bz.rem_euclid(crate::terrain::CHUNK_SIZE);
    if local_x == 0 {
        renderer.mark_chunk_dirty(cx - 1, cz);
    }
    if local_x == crate::terrain::CHUNK_SIZE - 1 {
        renderer.mark_chunk_dirty(cx + 1, cz);
    }
    if local_z == 0 {
        renderer.mark_chunk_dirty(cx, cz - 1);
    }
    if local_z == crate::terrain::CHUNK_SIZE - 1 {
        renderer.mark_chunk_dirty(cx, cz + 1);
    }
}

fn save_world(game: &Game, path: &Path) {
    // Rotates the existing file into world.bak.bwv first when its seed differs,
    // so a seed switch never silently destroys the previous persisted world.
    match World::from_game(game).save_with_backup(path) {
        Ok(()) => eprintln!("Saved world to {}", path.display()),
        Err(error) => eprintln!("{error}"),
    }
}

fn grab_cursor(window: &Window) {
    if window.set_cursor_grab(CursorGrabMode::Locked).is_err() {
        let _ = window.set_cursor_grab(CursorGrabMode::Confined);
    }
    window.set_cursor_visible(false);
}
