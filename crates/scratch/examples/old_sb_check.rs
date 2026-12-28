use rustflash_scratch::project_io::decode_old_project_from_data;
use std::path::{Path, PathBuf};

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect(&p, out);
        } else if p.extension().map(|x| x == "sb").unwrap_or(false) {
            if !p.file_name().unwrap().to_string_lossy().starts_with("._") {
                out.push(p);
            }
        }
    }
}

fn main() {
    let root = std::env::args().nth(1).unwrap_or_else(|| {
        "Legacy/Scratch/scratch-1.4.0.7.src/Projects".to_string()
    });
    let mut files = Vec::new();
    collect(Path::new(&root), &mut files);
    files.sort();
    let mut ok = 0;
    let mut fail = 0;
    for p in &files {
        let data = std::fs::read(p).unwrap();
        match decode_old_project_from_data(&data) {
            Some(loaded) => {
                ok += 1;
                if files.len() <= 12 || p.to_string_lossy().contains("Pong") {
                    let st = loaded.stage.borrow();
                    let mut s = format!(
                        "OK {} bytes={} stage={} vars={} scripts={} costumes={} sounds={} lists={} sprites={} stage_costume={:?}\n",
                        p.strip_prefix(&root).unwrap_or(p).display(),
                        data.len(),
                        st.obj_name,
                        st.variables.len(),
                        st.scripts.len(),
                        st.costumes.len(),
                        st.sounds.len(),
                        st.lists.len(),
                        loaded.sprites.len(),
                        st.costumes.first().map(|c| (
                            c.costume_name.clone(),
                            c.bitmap.as_ref().map(|b| (b.width, b.height)),
                        ))
                    );
                    for sp in &loaded.sprites {
                        let sp = sp.borrow();
                        let sd = sp.sprite.as_ref().unwrap();
                        let cos = sp.costumes.first().map(|c| {
                            (
                                c.costume_name.clone(),
                                c.bitmap.as_ref().map(|b| (b.width, b.height)),
                            )
                        });
                        let snd = sp.sounds.first().map(|s| {
                            (s.sound_name.clone(), s.format.clone(), s.sample_count, s.rate)
                        });
                        s.push_str(&format!(
                            "  sprite {} vis={} pos=({:.2},{:.2}) dir={:.4} scale=({},{}) rot={} drag={} vars={} scripts={} lists={} costume={:?} sound={:?}\n",
                            sp.obj_name,
                            sp.visible,
                            sd.scratch_x,
                            sd.scratch_y,
                            sd.direction,
                            sd.scale_x,
                            sd.scale_y,
                            sd.rotation_style,
                            sd.is_draggable,
                            sp.variables.len(),
                            sp.scripts.len(),
                            sp.lists.len(),
                            cos,
                            snd
                        ));
                    }
                    print!("{}", s);
                }
            }
            None => {
                fail += 1;
                println!("FAIL {}", p.display());
            }
        }
    }
    println!("TOTAL files={} ok={} fail={}", files.len(), ok, fail);
}
