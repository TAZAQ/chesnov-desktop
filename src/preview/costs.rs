//! Measure one change at a time against the same animated camera arc.
use super::*;
use std::fmt::Write;

#[derive(Resource, Clone, Copy, PartialEq, Debug)]
enum Case {
    Normal,
    NoMirror,
    NoShadows,
    NoPlants,
    NoInterior,
    NoPcss,
    NoSsr,
}

fn configure(
    mut commands: Commands,
    case: Res<Case>,
    mut sun: Single<&mut DirectionalLight>,
    mut mirrors: Query<&mut Camera, (With<Camera3d>, Without<IsDefaultUiCamera>)>,
    eye: Single<Entity, With<IsDefaultUiCamera>>,
    mut objects: Query<(&world::Object, &mut Visibility)>,
) {
    use Case::*;
    if *case == NoMirror {
        for mut camera in &mut mirrors {
            camera.is_active = false;
        }
    }
    if *case == NoSsr {
        commands
            .entity(*eye)
            .remove::<bevy::pbr::ScreenSpaceReflections>();
    }
    if !case.is_changed() {
        return;
    }
    sun.shadow_maps_enabled = *case != NoShadows;
    sun.contact_shadows_enabled = *case != NoShadows;
    sun.soft_shadow_size = (*case != NoPcss).then_some(0.055);
    for (object, mut visibility) in &mut objects {
        let group = match object.0.as_str() {
            "forest-trees" | "forest-understory" | "forest-flowers" | "forest-windthrow" => {
                NoPlants
            }
            "bed" | "library" | "kitchen" | "bath" | "wing" | "table" | "workbench" | "lamp"
            | "office-chair" | "chair-a" | "chair-b" | "sofa" | "cabinet" | "pendant" | "rug"
            | "computer" | "monitor" | "outlets" => NoInterior,
            _ => continue,
        };
        *visibility = if *case == group {
            Visibility::Hidden
        } else {
            Visibility::Inherited
        };
    }
}

#[test]
#[ignore = "isolate rendering costs at 3440 x 1440"]
fn measure_costs() {
    use Case::*;
    let (mut app, _target) = start_game_at(false, WORLD_SIZE);
    app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
        Duration::ZERO,
    ))
    .insert_resource(Normal)
    .add_systems(
        PostUpdate,
        configure.before(bevy::camera::visibility::VisibilitySystems::CheckVisibility),
    );
    let full = std::env::var("CHESNOV_FULL_REFLECTION").as_deref() == Ok("1");
    let mut csv = String::from("view,case,frame,milliseconds,main_ms,render_ms,gpu_ms\n");
    for (name, x, z, yaw, pitch) in [
        ("deck", 0., -5.34, 0., -0.21),
        ("pier", -2.5, -23.92, std::f32::consts::PI, 0.17),
        ("lounge", 0., 2.85, 0., -0.07),
    ] {
        *app.world_mut().resource_mut::<Walk>() = Walk {
            position: Vec2::new(x, z),
            yaw,
            pitch,
            hud: false,
            ..default()
        };
        for case in [
            Normal, NoMirror, NoShadows, NoPlants, NoInterior, NoPcss, NoSsr,
        ] {
            if full && case != Normal || case == NoSsr && name != "lounge" {
                continue;
            }
            app.insert_resource(case);
            let sweep = |app: &mut App, i: usize, n: usize| {
                app.world_mut().resource_mut::<Walk>().yaw =
                    yaw + 0.24 * (std::f32::consts::TAU * i as f32 / n as f32).sin();
            };
            for i in 0..50 {
                sweep(&mut app, i, 50);
                app.update();
            }
            let mut frames = Vec::new();
            for (i, s) in timings::measure(&mut app, 120, |a, i| sweep(a, i, 120))
                .iter()
                .enumerate()
            {
                writeln!(csv, "{name},{case:?},{i},{}", s.csv()).unwrap();
                frames.push(s.frame);
            }
            println!("{name} {case:?}");
            report_intervals(&mut frames);
        }
    }
    std::fs::write(
        if full {
            "target/costs-full.csv"
        } else {
            "target/costs.csv"
        },
        csv,
    )
    .unwrap();
}
