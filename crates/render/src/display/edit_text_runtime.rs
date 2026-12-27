impl DisplayList {
    /// Apply an ActionScript variable update to matching non-focused EditText
    /// objects (C++ `SObject::UpdateEditText`).
    pub fn update_edit_vars(&mut self, tid: usize, name: &str, value: &str) {
        let n = self.objects.len();
        let mut hits: Vec<usize> = Vec::new();
        for i in 0..n {
            let o = &self.objects[i];
            if !o.alive || o.edit.is_none() {
                continue;
            }
            if self.focus_edit == Some(i) {
                continue;
            }
            let tid_ok = o.owner_thread == Some(tid) || (o.owner_thread.is_none() && tid == self.root_thread_tid());
            if !tid_ok {
                continue;
            }
            if let Some(c) = o.character.as_ref() {
                if let Character::EditText(def) = &**c {
                    if !def.variable_name.is_empty() && def.variable_name.eq_ignore_ascii_case(name) {
                        hits.push(i);
                    }
                }
            }
        }
        for i in hits {
            let units = string_to_text(value);
            let changed = match self.objects[i].edit.as_mut() {
                Some(st) => {
                    if st.text != units {
                        st.set_text(units);
                        true
                    } else {
                        false
                    }
                }
                None => false,
            };
            if changed {
                self.invalidate_object(i);
            }
        }
    }

    /// Find an EditText bound to variable `name` in thread `tid` (C++
    /// `SObject::ScrollEditText` / `UpdateEditText` name matching).
    fn find_edit_var(&self, tid: usize, name: &str) -> Option<usize> {
        for (i, o) in self.objects.iter().enumerate() {
            if !o.alive || o.edit.is_none() {
                continue;
            }
            let tid_ok = o.owner_thread == Some(tid) || (o.owner_thread.is_none() && tid == self.root_thread_tid());
            if !tid_ok {
                continue;
            }
            if let Some(c) = o.character.as_ref() {
                if let Character::EditText(def) = &**c {
                    if !def.variable_name.is_empty() && def.variable_name.eq_ignore_ascii_case(name) {
                        return Some(i);
                    }
                }
            }
        }
        None
    }

    /// Read `<editvar>.scroll` (1-based) or `<editvar>.maxscroll` (1-based).
    pub fn edit_scroll_get(&self, tid: usize, name: &str, max: bool) -> Option<i32> {
        let i = self.find_edit_var(tid, name)?;
        let def = self.edit_def(i)?;
        let st = self.objects[i].edit.as_ref()?;
        let layout = build_layout(&def, st, &self.dictionary);
        if max {
            Some(layout.max_vscroll() as i32 + 1)
        } else {
            Some(st.vscroll as i32 + 1)
        }
    }

    /// Write `<editvar>.scroll` (1-based, clamped to [1, maxscroll+1]).
    pub fn edit_scroll_set(&mut self, tid: usize, name: &str, value: i32) -> bool {
        let Some(i) = self.find_edit_var(tid, name) else { return false };
        let Some(def) = self.edit_def(i) else { return false };
        let max_scroll = {
            let Some(st) = self.objects[i].edit.as_ref() else { return false };
            build_layout(&def, st, &self.dictionary).max_vscroll() as i32
        };
        let mut v = value - 1;
        if v < 0 {
            v = 0;
        } else if v > max_scroll {
            v = max_scroll;
        }
        if let Some(st) = self.objects[i].edit.as_mut() {
            if st.vscroll != v as usize {
                st.vscroll = v as usize;
                self.invalidate_object(i);
            }
        }
        true
    }

    fn root_thread_tid(&self) -> usize {
        // The player root thread owns the root object's top-level container.
        for (ti, t) in self.threads.iter().enumerate() {
            if let Some(t) = t {
                if t.alive && t.root_object == Some(self.root) {
                    return ti;
                }
            }
        }
        0
    }
}
