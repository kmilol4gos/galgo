use crate::term::BufWrite as _;
use alloc::{string::String, vec::Vec};

#[derive(Clone, Debug)]
pub struct Grid {
    size: Size,
    pos: Pos,
    saved_pos: Pos,
    rows: Vec<crate::row::Row>,
    scroll_top: u16,
    scroll_bottom: u16,
    origin_mode: bool,
    saved_origin_mode: bool,
    scrollback: Option<ScrollbackState>,
}

#[derive(Clone, Debug)]
struct ScrollbackState {
    rows: alloc::collections::VecDeque<crate::row::Row>,
    capacity: usize,
    offset: usize,
    /// The number of rows of scrollback there *would* be if the scrollback
    /// capacity were unlimited.
    unbounded_len: usize,
    /// GALGO (historial absoluto, ver PATCH-GALGO.md): filas que han entrado al historial menos las que volvieron a la
    /// pantalla. Es el índice absoluto de la fila 0 de la pantalla: la fila `i` del historial es la `total - len + i`.
    total: u64,
    /// GALGO: cambia cuando el contenido del historial se reescribe (reflow, borrado): los índices anteriores no valen.
    epoca: u64,
}

#[derive(Clone, Copy, Debug)]
pub enum Scrollback {
    Disabled,
    Enabled { capacity: usize },
}

impl Grid {
    pub fn new(size: Size, scrollback: Scrollback) -> Self {
        let scrollback = match scrollback {
            Scrollback::Disabled => None,
            Scrollback::Enabled { capacity } => Some(ScrollbackState {
                rows: alloc::collections::VecDeque::new(),
                capacity,
                offset: 0,
                unbounded_len: 0,
                total: 0,
                epoca: 0,
            }),
        };
        Self {
            size,
            pos: Pos::default(),
            saved_pos: Pos::default(),
            rows: Vec::new(),
            scroll_top: 0,
            scroll_bottom: size.rows() - 1,
            origin_mode: false,
            saved_origin_mode: false,
            scrollback,
        }
    }

    pub fn allocate_rows(&mut self) {
        if self.rows.is_empty() {
            self.rows.resize_with(usize::from(self.size.rows()), || {
                crate::row::Row::new(self.size.cols())
            });
        }
    }

    pub fn clear(&mut self) {
        self.pos = Pos::default();
        self.saved_pos = Pos::default();
        for row in self.drawing_rows_mut() {
            row.reset();
        }
        self.scroll_top = 0;
        self.scroll_bottom = self.size.rows() - 1;
        self.origin_mode = false;
        self.saved_origin_mode = false;
    }

    pub fn size(&self) -> Size {
        self.size
    }

    pub fn set_size<F>(&mut self, size: Size, on_row: F)
    where
        F: FnMut(&crate::row::Row),
    {
        if size == self.size {
            return;
        }

        // xterm always resets the scroll region and scrollback offset when the
        // screen is resized. La región ocupa la pantalla NUEVA: antes se usaba el alto anterior, y al crecer las filas
        // añadidas quedaban fuera de la región (vim tras redimensionar no pintaba sus últimas filas).
        self.scroll_top = 0;
        self.scroll_bottom = size.rows() - 1;
        if let Some(scrollback) = &mut self.scrollback {
            scrollback.offset = 0;
        }

        // GALGO (reflow, ver PATCH-GALGO.md): al cambiar el ancho de la pantalla principal, las líneas envueltas se
        // reacomodan. El alto solo no altera el contenido, así que ese caso sigue por el camino de siempre.
        if size.cols() != self.size.cols() && self.scrollback.is_some() && !self.rows.is_empty() {
            self.reflow_historial(size.cols());
        }

        let new_row = || crate::row::Row::new(size.cols());
        let diff = self.size.rows().abs_diff(size.rows());
        // `rows` might be empty if this is the alternate screen and the rows
        // haven't been allocated (Self::allocate_rows) yet.
        let is_empty = self.rows.is_empty();
        let pos_diff = if is_empty {
            0
        } else if size.rows() < self.size.rows() {
            let num_excess_bottom = self.size.rows() - self.pos.row - 1;
            let num_pushed = diff.saturating_sub(num_excess_bottom);
            self.scroll_up(num_pushed, on_row);
            self.rows.truncate(size.rows().into());
            num_pushed
        } else if let Some(scrollback) = &mut self.scrollback {
            let num_pulled = u16::try_from(scrollback.unbounded_len)
                .unwrap_or(u16::MAX)
                .min(diff);
            // Number of rows actually pulled from scrollback.
            let num_pulled_scrollback =
                scrollback.rows.len().min(num_pulled.into());
            // Number of blank rows inserted at the top, because our scrollback
            // buffer isn't as large as the theoretical amount of scrollback
            // an unbounded terminal would have.
            let num_pulled_blank =
                usize::from(num_pulled) - num_pulled_scrollback;
            let pulled =
                core::iter::repeat_with(new_row)
                    .take(num_pulled_blank)
                    .chain(scrollback.rows.drain(
                        scrollback.rows.len() - num_pulled_scrollback..,
                    ));
            self.rows.splice(0..0, pulled);
            self.rows.resize_with(size.rows().into(), new_row);
            scrollback.unbounded_len -= usize::from(num_pulled);
            scrollback.total = scrollback.total.saturating_sub(u64::from(num_pulled));
            num_pulled
        } else {
            self.rows.resize_with(size.rows().into(), new_row);
            0
        };

        if let Some(row) = self.rows.last_mut() {
            // The last row is maintained to always be a valid row
            row.wrap(false);
        }
        for row in &mut self.rows {
            row.resize(size.cols(), crate::Cell::new());
        }

        // Maintain the cursor position relative to the bottom-left corner of
        // the screen.
        if size.rows() < self.size.rows() {
            self.pos.row = self.pos.row.saturating_sub(pos_diff);
            self.saved_pos.row = self
                .saved_pos
                .row
                .saturating_sub(pos_diff)
                .min(size.rows() - 1);
        } else {
            self.pos.row += pos_diff;
            self.saved_pos.row += pos_diff;
        }

        self.pos.col = self.pos.col.min(size.cols() - 1);
        self.saved_pos.col = self.saved_pos.col.min(size.cols() - 1);
        self.scroll_bottom = size.rows() - 1;
        self.size = size;

        if !is_empty {
            debug_assert_eq!(self.rows.len(), usize::from(self.size.rows()));
        }
        debug_assert!(self.pos.row < self.size.rows());
        debug_assert!(self.pos.col < self.size.cols());
        debug_assert!(self.saved_pos.row < self.size.rows());
        debug_assert!(self.saved_pos.col < self.size.cols());
    }

    /// GALGO (reflow): al cambiar el ancho de la pantalla principal, se reacomodan el historial y la salida de la pantalla,
    /// pero NO el bloque del prompt en curso (desde su primera línea hasta el cursor, y lo que hay debajo): es lo que el
    /// shell redibuja al recibir SIGWINCH subiendo el cursor según el ancho anterior. El bloque se corta o rellena al
    /// ancho nuevo; el resto se reparte sin perder texto (las líneas envueltas se unen y se vuelven a partir).
    /// El bloque se detecta por heurística (ver `inicio_del_prompt`), porque el shell no siempre emite OSC 133.
    fn reflow_historial(&mut self, cols: u16) {
        let w = usize::from(cols);
        let alto = self.rows.len();
        let cursor = usize::from(self.pos.row).min(alto.saturating_sub(1));
        let b = inicio_del_prompt(&self.rows, cursor);
        let Some(scrollback) = &mut self.scrollback else { return };
        // 1. Parte reacomodable: historial y filas de la pantalla antes del bloque, en líneas lógicas y vueltas a partir.
        let mut superior = repartir(scrollback.rows.iter().chain(self.rows[..b].iter()), w);
        // 2. El bloque del prompt se corta o rellena; la primera fila ya no continúa nada de arriba.
        let mut bloque: Vec<crate::row::Row> = self.rows[b..].iter().map(|f| cortar(f, w, false)).collect();
        if let Some(primera) = bloque.first_mut() {
            primera.wrap(false);
        }
        // 3. La pantalla son las últimas `b` filas de la parte superior (rellenada arriba con filas en blanco si faltan);
        //    lo anterior pasa al historial, del que se descarta lo más antiguo que no cabe.
        let n = superior.len().saturating_sub(b);
        let antiguas: Vec<crate::row::Row> = superior.drain(..n).collect();
        while superior.len() < b {
            superior.insert(0, crate::row::Row::new(cols));
        }
        let cap = scrollback.capacity;
        let mut historial: alloc::collections::VecDeque<crate::row::Row> = antiguas.into_iter().collect();
        while historial.len() > cap {
            historial.pop_front();
        }
        scrollback.unbounded_len = historial.len();
        scrollback.total = historial.len() as u64;
        scrollback.epoca += 1;
        scrollback.rows = historial;
        scrollback.offset = 0;
        superior.extend(bloque);
        self.rows = superior.into_iter().collect();
        // El cursor no cambia de fila (la parte superior siempre ocupa `b` filas) y se limita a la nueva anchura.
        self.pos.col = self.pos.col.min(cols.saturating_sub(1));
    }

    pub fn pos(&self) -> Pos {
        self.pos
    }

    pub fn set_pos(&mut self, mut pos: Pos) {
        if self.origin_mode {
            pos.row = pos.row.saturating_add(self.scroll_top);
        }
        self.pos = pos;
        self.row_clamp_top(self.origin_mode);
        self.row_clamp_bottom(self.origin_mode);
        self.col_clamp();
    }

    pub fn save_cursor(&mut self) {
        self.saved_pos = self.pos;
        self.saved_origin_mode = self.origin_mode;
    }

    pub fn restore_cursor(&mut self) {
        self.pos = self.saved_pos;
        self.origin_mode = self.saved_origin_mode;
    }

    pub fn visible_rows(&self) -> impl Iterator<Item = &crate::row::Row> {
        self.scrollback
            .as_ref()
            .map(|s| s.rows.iter().skip(s.rows.len() - s.offset))
            .into_iter()
            .flatten()
            .chain(&self.rows)
            .take(self.rows.len())
    }

    pub fn drawing_rows(&self) -> impl Iterator<Item = &crate::row::Row> {
        self.rows.iter()
    }

    pub fn drawing_rows_mut(
        &mut self,
    ) -> impl Iterator<Item = &mut crate::row::Row> {
        self.rows.iter_mut()
    }

    pub fn visible_row(&self, row: u16) -> Option<&crate::row::Row> {
        self.visible_rows().nth(usize::from(row))
    }

    pub fn drawing_row(&self, row: u16) -> Option<&crate::row::Row> {
        self.drawing_rows().nth(usize::from(row))
    }

    pub fn drawing_row_mut(
        &mut self,
        row: u16,
    ) -> Option<&mut crate::row::Row> {
        self.drawing_rows_mut().nth(usize::from(row))
    }

    pub fn current_row_mut(&mut self) -> &mut crate::row::Row {
        self.drawing_row_mut(self.pos.row)
            // we assume self.pos.row is always valid
            .unwrap()
    }

    pub fn visible_cell(&self, pos: Pos) -> Option<&crate::Cell> {
        self.visible_row(pos.row).and_then(|r| r.get(pos.col))
    }

    pub fn drawing_cell(&self, pos: Pos) -> Option<&crate::Cell> {
        self.drawing_row(pos.row).and_then(|r| r.get(pos.col))
    }

    pub fn drawing_cell_mut(&mut self, pos: Pos) -> Option<&mut crate::Cell> {
        self.drawing_row_mut(pos.row)
            .and_then(|r| r.get_mut(pos.col))
    }

    pub fn scrollback_capacity(&self) -> usize {
        self.scrollback.as_ref().map_or(0, |s| s.capacity)
    }

    pub fn scrollback_len(&self) -> usize {
        self.scrollback.as_ref().map_or(0, |s| s.rows.len())
    }

    pub fn scrollback(&self) -> usize {
        self.scrollback.as_ref().map_or(0, |s| s.offset)
    }

    /// GALGO: (índice absoluto de la fila 0 de la pantalla, época del historial).
    pub fn historia(&self) -> (u64, u64) {
        self.scrollback.as_ref().map_or((0, 0), |s| (s.total, s.epoca))
    }

    /// Ensures every visible row of scrollback is at least the width of the
    /// screen.
    fn grow_visible_scrollback(scrollback: &mut ScrollbackState, size: Size) {
        let scrollback_len = scrollback.rows.len();
        scrollback
            .rows
            .iter_mut()
            .skip(scrollback_len - scrollback.offset)
            .take(size.rows().into())
            .for_each(|row| {
                row.grow(size.cols(), crate::cell::Cell::new());
            });
    }

    pub fn set_scrollback(&mut self, rows: usize) {
        let Some(scrollback) = &mut self.scrollback else {
            return;
        };
        scrollback.offset = rows.min(scrollback.rows.len());
        Self::grow_visible_scrollback(scrollback, self.size);
    }

    pub fn write_contents(&self, contents: &mut String) {
        let mut wrapping = false;
        for row in self.visible_rows() {
            row.write_contents(contents, 0, self.size.cols(), wrapping);
            if !row.wrapped() {
                contents.push('\n');
            }
            wrapping = row.wrapped();
        }

        while contents.ends_with('\n') {
            contents.truncate(contents.len() - 1);
        }
    }

    pub fn write_contents_formatted(
        &self,
        contents: &mut String,
    ) -> crate::attrs::Attrs {
        crate::term::ClearAttrs.write_buf(contents);
        crate::term::ClearScreen.write_buf(contents);

        let mut prev_attrs = crate::attrs::Attrs::default();
        let mut prev_pos = Pos::default();
        let mut wrapping = false;

        for (i, row) in self.visible_rows().enumerate() {
            // we limit the number of cols to a u16 (see Size), so
            // visible_rows() can never return more rows than will fit
            let i = i.try_into().unwrap();
            let (new_pos, new_attrs) = row.write_contents_formatted(
                contents,
                0,
                self.size.cols(),
                i,
                wrapping,
                Some(prev_pos),
                Some(prev_attrs),
            );
            prev_pos = new_pos;
            prev_attrs = new_attrs;
            wrapping = row.wrapped();
        }

        self.write_cursor_position_formatted(
            contents,
            Some(prev_pos),
            Some(prev_attrs),
        );

        prev_attrs
    }

    pub fn write_contents_formatted_basic(
        &self,
        writer: &mut impl alloc::fmt::Write,
        range: crate::capture::BasicFormattedCaptureRange<'_>,
    ) -> alloc::fmt::Result {
        fn write<'a>(
            rows: impl Iterator<Item = &'a crate::row::Row>,
            writer: &mut impl alloc::fmt::Write,
            state: &mut crate::capture::BasicFormattedCaptureState,
        ) -> alloc::fmt::Result {
            rows.map(crate::capture::RowContents)
                .try_for_each(|row| row.write_formatted_basic(writer, state))
        }
        match range {
            crate::capture::BasicFormattedCaptureRange::Full(state) => {
                if let Some(scrollback) = &self.scrollback {
                    write(scrollback.rows.iter(), writer, state)?;
                }
                write(self.rows.iter(), writer, state)
            }
            crate::capture::BasicFormattedCaptureRange::Visible => write(
                self.visible_rows(),
                writer,
                &mut crate::capture::BasicFormattedCaptureState::new(),
            ),
        }
    }

    pub fn write_contents_diff(
        &self,
        contents: &mut String,
        prev: &Self,
        mut prev_attrs: crate::attrs::Attrs,
    ) -> crate::attrs::Attrs {
        let mut prev_pos = prev.pos;
        let mut wrapping = false;
        let mut prev_wrapping = false;
        for (i, (row, prev_row)) in
            self.visible_rows().zip(prev.visible_rows()).enumerate()
        {
            // we limit the number of cols to a u16 (see Size), so
            // visible_rows() can never return more rows than will fit
            let i = i.try_into().unwrap();
            let (new_pos, new_attrs) = row.write_contents_diff(
                contents,
                prev_row,
                0,
                self.size.cols(),
                i,
                wrapping,
                prev_wrapping,
                prev_pos,
                prev_attrs,
            );
            prev_pos = new_pos;
            prev_attrs = new_attrs;
            wrapping = row.wrapped();
            prev_wrapping = prev_row.wrapped();
        }

        self.write_cursor_position_formatted(
            contents,
            Some(prev_pos),
            Some(prev_attrs),
        );

        prev_attrs
    }

    pub fn write_cursor_position_formatted(
        &self,
        contents: &mut String,
        prev_pos: Option<Pos>,
        prev_attrs: Option<crate::attrs::Attrs>,
    ) {
        let prev_attrs = prev_attrs.unwrap_or_default();
        // writing a character to the last column of a row doesn't wrap the
        // cursor immediately - it waits until the next character is actually
        // drawn. it is only possible for the cursor to have this kind of
        // position after drawing a character though, so if we end in this
        // position, we need to redraw the character at the end of the row.
        if prev_pos != Some(self.pos) && self.pos.col >= self.size.cols() {
            let mut pos = Pos {
                row: self.pos.row,
                col: self.size.cols() - 1,
            };
            if self
                .drawing_cell(pos)
                // we assume self.pos.row is always valid, and self.size.cols
                // - 1 is always a valid column
                .unwrap()
                .is_wide_continuation()
            {
                pos.col = self.size.cols() - 2;
            }
            let cell =
                // we assume self.pos.row is always valid, and self.size.cols
                // - 2 must be a valid column because self.size.cols - 1 is
                // always valid and we just checked that the cell at
                // self.size.cols - 1 is a wide continuation character, which
                // means that the first half of the wide character must be
                // before it
                self.drawing_cell(pos).unwrap();
            if cell.has_contents() {
                if let Some(prev_pos) = prev_pos {
                    crate::term::MoveFromTo::new(prev_pos, pos)
                        .write_buf(contents);
                } else {
                    crate::term::MoveTo::new(pos).write_buf(contents);
                }
                cell.attrs().write_escape_code_diff(contents, &prev_attrs);
                contents.push_str(cell.contents());
                prev_attrs.write_escape_code_diff(contents, cell.attrs());
            } else {
                // if the cell doesn't have contents, we can't have gotten
                // here by drawing a character in the last column. this means
                // that as far as i'm aware, we have to have reached here from
                // a newline when we were already after the end of an earlier
                // row. in the case where we are already after the end of an
                // earlier row, we can just write a few newlines, otherwise we
                // also need to do the same as above to get ourselves to after
                // the end of a row.
                let mut found = false;
                for i in (0..self.pos.row).rev() {
                    pos.row = i;
                    pos.col = self.size.cols() - 1;
                    if self
                        .drawing_cell(pos)
                        // i is always less than self.pos.row, which we assume
                        // to be always valid, so it must also be valid.
                        // self.size.cols - 1 is always a valid col.
                        .unwrap()
                        .is_wide_continuation()
                    {
                        pos.col = self.size.cols() - 2;
                    }
                    let cell = self
                        .drawing_cell(pos)
                        // i is always less than self.pos.row, which we assume
                        // to be always valid, so it must also be valid.
                        // self.size.cols - 2 is valid because self.size.cols
                        // - 1 is always valid, and col gets set to
                        // self.size.cols - 2 when the cell at self.size.cols
                        // - 1 is a wide continuation character, meaning that
                        // the first half of the wide character must be before
                        // it
                        .unwrap();
                    if cell.has_contents() {
                        if let Some(prev_pos) = prev_pos {
                            if prev_pos.row != i
                                || prev_pos.col < self.size.cols()
                            {
                                crate::term::MoveFromTo::new(prev_pos, pos)
                                    .write_buf(contents);
                                cell.attrs().write_escape_code_diff(
                                    contents,
                                    &prev_attrs,
                                );
                                contents.push_str(cell.contents());
                                prev_attrs.write_escape_code_diff(
                                    contents,
                                    cell.attrs(),
                                );
                            }
                        } else {
                            crate::term::MoveTo::new(pos).write_buf(contents);
                            cell.attrs().write_escape_code_diff(
                                contents,
                                &prev_attrs,
                            );
                            contents.push_str(cell.contents());
                            prev_attrs.write_escape_code_diff(
                                contents,
                                cell.attrs(),
                            );
                        }
                        contents.push_str(
                            &"\n".repeat(usize::from(self.pos.row - i)),
                        );
                        found = true;
                        break;
                    }
                }

                // this can happen if you get the cursor off the end of a row,
                // and then do something to clear the end of the current row
                // without moving the cursor (IL, DL, ED, EL, etc). we know
                // there can't be something in the last column because we
                // would have caught that above, so it should be safe to
                // overwrite it.
                if !found {
                    pos = Pos {
                        row: self.pos.row,
                        col: self.size.cols() - 1,
                    };
                    if let Some(prev_pos) = prev_pos {
                        crate::term::MoveFromTo::new(prev_pos, pos)
                            .write_buf(contents);
                    } else {
                        crate::term::MoveTo::new(pos).write_buf(contents);
                    }
                    contents.push(' ');
                    // we know that the cell has no contents, but it still may
                    // have drawing attributes (background color, etc)
                    let end_cell = self
                        .drawing_cell(pos)
                        // we assume self.pos.row is always valid, and
                        // self.size.cols - 1 is always a valid column
                        .unwrap();
                    end_cell
                        .attrs()
                        .write_escape_code_diff(contents, &prev_attrs);
                    crate::term::SaveCursor.write_buf(contents);
                    crate::term::Backspace.write_buf(contents);
                    crate::term::EraseChar::new(1).write_buf(contents);
                    crate::term::RestoreCursor.write_buf(contents);
                    prev_attrs
                        .write_escape_code_diff(contents, end_cell.attrs());
                }
            }
        } else if let Some(prev_pos) = prev_pos {
            crate::term::MoveFromTo::new(prev_pos, self.pos)
                .write_buf(contents);
        } else {
            crate::term::MoveTo::new(self.pos).write_buf(contents);
        }
    }

    pub fn erase_all(&mut self, attrs: crate::attrs::Attrs) {
        for row in self.drawing_rows_mut() {
            row.clear(attrs);
        }
    }

    pub fn erase_all_forward(&mut self, attrs: crate::attrs::Attrs) {
        let pos = self.pos;
        for row in self.drawing_rows_mut().skip(usize::from(pos.row) + 1) {
            row.clear(attrs);
        }

        self.erase_row_forward(attrs);
    }

    pub fn erase_all_backward(&mut self, attrs: crate::attrs::Attrs) {
        let pos = self.pos;
        for row in self.drawing_rows_mut().take(usize::from(pos.row)) {
            row.clear(attrs);
        }

        self.erase_row_backward(attrs);
    }

    pub fn erase_all_scrollback<F>(&mut self, mut on_row: F)
    where
        F: FnMut(&crate::row::Row),
    {
        if let Some(scrollback) = &mut self.scrollback {
            for row in scrollback.rows.drain(..) {
                on_row(&row);
            }
            scrollback.unbounded_len = 0;
            scrollback.offset = 0;
            scrollback.total = 0;
            scrollback.epoca += 1;
        }
    }

    pub fn erase_row(&mut self, attrs: crate::attrs::Attrs) {
        self.current_row_mut().clear(attrs);
    }

    pub fn erase_row_forward(&mut self, attrs: crate::attrs::Attrs) {
        let size = self.size;
        let pos = self.pos;
        let row = self.current_row_mut();
        for col in pos.col..size.cols() {
            row.erase(col, attrs);
        }
    }

    pub fn erase_row_backward(&mut self, attrs: crate::attrs::Attrs) {
        let size = self.size;
        let pos = self.pos;
        let row = self.current_row_mut();
        for col in 0..=pos.col.min(size.cols() - 1) {
            row.erase(col, attrs);
        }
    }

    pub fn insert_cells(&mut self, count: u16) {
        let pos = self.pos;
        let row = self.current_row_mut();
        row.insert(pos.col, count);
    }

    pub fn delete_cells(&mut self, count: u16) {
        let size = self.size;
        let pos = self.pos;
        let row = self.current_row_mut();
        row.remove(pos.col..pos.col.saturating_add(count).min(size.cols()));
    }

    pub fn erase_cells(&mut self, count: u16, attrs: crate::attrs::Attrs) {
        let size = self.size;
        let pos = self.pos;
        let row = self.current_row_mut();
        for col in pos.col..((pos.col.saturating_add(count)).min(size.cols()))
        {
            row.erase(col, attrs);
        }
    }

    pub fn insert_lines(&mut self, count: u16) {
        if count == 0 {
            return;
        }
        if !(self.scroll_top..=self.scroll_bottom).contains(&self.pos.row) {
            return;
        }
        let between = &mut self.rows
            [usize::from(self.pos.row)..=usize::from(self.scroll_bottom)];
        let num_between = between.len();
        let num_removed = usize::from(count).min(num_between);
        between.rotate_right(num_removed);
        for row in &mut between[..num_removed] {
            row.reset();
        }
        // self.scroll_bottom is maintained to always be a valid row
        self.rows[usize::from(self.scroll_bottom)].wrap(false);
    }

    pub fn delete_lines(&mut self, count: u16) {
        if !(self.scroll_top..=self.scroll_bottom).contains(&self.pos.row) {
            return;
        }
        let between = &mut self.rows
            [usize::from(self.pos.row)..=usize::from(self.scroll_bottom)];
        let num_between = between.len();
        let num_removed = usize::from(count).min(num_between);
        for row in &mut between[..num_removed] {
            row.reset();
        }
        between.rotate_left(num_removed);
    }

    pub fn scroll_up<F>(&mut self, count: u16, mut on_row: F)
    where
        F: FnMut(&crate::row::Row),
    {
        // This can be true even when `self.scrollback` is `None`; it controls
        // whether we call the `on_row` callback.
        let scrollback_enabled = self.scroll_top == 0;
        let between = &mut self.rows
            [usize::from(self.scroll_top)..=usize::from(self.scroll_bottom)];
        let num_between = between.len();
        let count = usize::from(count).min(num_between);

        // Number of to-be-removed rows.
        let num_removed = count.min(num_between);
        let new_row = || crate::row::Row::new(self.size.cols());

        if let Some(scrollback) =
            self.scrollback.as_mut().filter(|_| scrollback_enabled)
        {
            scrollback.unbounded_len =
                scrollback.unbounded_len.saturating_add(num_removed);
            scrollback.total += num_removed as u64;

            // Number of rows that will be pushed to the scrollback.
            let num_pushed = count.min(scrollback.capacity);

            // Scrollback length is capped at `scrollback.capacity`. These rows
            // will be lost, so just remove them now to avoid allocating.
            let scrollback_overflow = (scrollback.rows.len() + num_pushed)
                .saturating_sub(scrollback.capacity);
            for row in scrollback.rows.drain(0..scrollback_overflow) {
                on_row(&row);
            }

            // Number of rows that will simply be reset rather than pushed to
            // the scrollback.
            let num_reset = num_removed - num_pushed;

            for row in &mut between[..num_reset] {
                on_row(row);
                row.reset();
            }

            scrollback.rows.extend(
                between[num_reset..num_removed].iter_mut().map(|row| {
                    row.trim();
                    core::mem::replace(row, new_row())
                }),
            );

            if scrollback.offset > 0 {
                scrollback.offset = scrollback
                    .offset
                    .saturating_add(count)
                    .min(scrollback.rows.len());
            }
            Self::grow_visible_scrollback(scrollback, self.size);
        } else {
            for row in &mut between[..num_removed] {
                if scrollback_enabled {
                    on_row(row);
                }
                row.reset();
            }
        }

        // Finally, rotate the rows so the "removed" ones (which have now been
        // reset to empty) are at the bottom.
        between.rotate_left(num_removed);
    }

    pub fn scroll_down(&mut self, count: u16) {
        if count == 0 {
            return;
        }
        let between = &mut self.rows
            [usize::from(self.scroll_top)..=usize::from(self.scroll_bottom)];
        let num_between = between.len();
        let num_removed = usize::from(count).min(num_between);
        between.rotate_right(num_removed);
        for row in &mut between[..num_removed] {
            row.reset();
        }
        // self.scroll_bottom is maintained to always be a valid row
        self.rows[usize::from(self.scroll_bottom)].wrap(false);
    }

    pub fn set_scroll_region(&mut self, top: u16, bottom: u16) {
        let bottom = bottom.min(self.size().rows() - 1);
        if top < bottom {
            self.scroll_top = top;
            self.scroll_bottom = bottom;
        } else {
            self.scroll_top = 0;
            self.scroll_bottom = self.size().rows() - 1;
        }
        // galgo: DECSTBM lleva el cursor al inicio de la página (al del margen solo con origin mode), como xterm.
        self.pos.row = if self.origin_mode { self.scroll_top } else { 0 };
        self.pos.col = 0;
    }

    fn in_scroll_region(&self) -> bool {
        self.pos.row >= self.scroll_top && self.pos.row <= self.scroll_bottom
    }

    /// galgo: para DECRQM.
    pub fn origin_mode(&self) -> bool {
        self.origin_mode
    }

    pub fn set_origin_mode(&mut self, mode: bool) {
        self.origin_mode = mode;
        self.set_pos(Pos { row: 0, col: 0 });
    }

    pub fn row_inc_clamp(&mut self, count: u16) {
        let in_scroll_region = self.in_scroll_region();
        self.pos.row = self.pos.row.saturating_add(count);
        self.row_clamp_bottom(in_scroll_region);
    }

    pub fn row_inc_scroll<F>(&mut self, count: u16, on_row: F) -> u16
    where
        F: FnMut(&crate::row::Row),
    {
        let in_scroll_region = self.in_scroll_region();
        self.pos.row = self.pos.row.saturating_add(count);
        let lines = self.row_clamp_bottom(in_scroll_region);
        if in_scroll_region {
            self.scroll_up(lines, on_row);
            lines
        } else {
            0
        }
    }

    pub fn row_dec_clamp(&mut self, count: u16) {
        let in_scroll_region = self.in_scroll_region();
        self.pos.row = self.pos.row.saturating_sub(count);
        self.row_clamp_top(in_scroll_region);
    }

    pub fn row_dec_scroll(&mut self, count: u16) {
        let in_scroll_region = self.in_scroll_region();
        // need to account for clamping by both row_clamp_top and by
        // saturating_sub
        let extra_lines = count.saturating_sub(self.pos.row);
        self.pos.row = self.pos.row.saturating_sub(count);
        let lines = self.row_clamp_top(in_scroll_region);
        self.scroll_down(lines + extra_lines);
    }

    pub fn row_set(&mut self, i: u16) {
        self.pos.row = i;
        self.row_clamp();
    }

    pub fn col_inc(&mut self, count: u16) {
        self.pos.col = self.pos.col.saturating_add(count);
    }

    pub fn col_inc_clamp(&mut self, count: u16) {
        self.pos.col = self.pos.col.saturating_add(count);
        self.col_clamp();
    }

    pub fn col_dec(&mut self, count: u16) {
        self.pos.col = self.pos.col.saturating_sub(count);
    }

    pub fn col_tab(&mut self) {
        self.pos.col -= self.pos.col % 8;
        self.pos.col = self.pos.col.saturating_add(8);
        self.col_clamp();
    }

    pub fn col_set(&mut self, i: u16) {
        self.pos.col = i;
        self.col_clamp();
    }

    pub fn col_wrap<F>(&mut self, width: u16, wrap: bool, on_row: F)
    where
        F: FnMut(&crate::row::Row),
    {
        if self.pos.col <= self.size.cols() - width {
            // we haven't reached the end of the row yet
            return;
        }

        let mut prev_pos = self.pos;
        self.pos.col = 0;
        let scrolled = self.row_inc_scroll(1, on_row);
        if prev_pos.row == 0 && scrolled > 0 {
            // we're trying to scroll but we're already at the top of the
            // grid - this can happen when the grid height is set to 1. in
            // this case, we want to do the scrolling (via row_inc_scroll)
            // but don't want to set the wrap state (since it never makes
            // sense on a 1-height grid).
            return;
        }

        prev_pos.row -= scrolled;
        let new_pos = self.pos;
        self.drawing_row_mut(prev_pos.row)
            // we assume self.pos.row is always valid, and so prev_pos.row
            // must be valid because it is always less than or equal to
            // self.pos.row
            .unwrap()
            .wrap(wrap && prev_pos.row + 1 == new_pos.row);
    }

    fn row_clamp_top(&mut self, limit_to_scroll_region: bool) -> u16 {
        if limit_to_scroll_region && self.pos.row < self.scroll_top {
            let rows = self.scroll_top - self.pos.row;
            self.pos.row = self.scroll_top;
            rows
        } else {
            0
        }
    }

    fn row_clamp_bottom(&mut self, limit_to_scroll_region: bool) -> u16 {
        let bottom = if limit_to_scroll_region {
            self.scroll_bottom
        } else {
            self.size.rows() - 1
        };
        if self.pos.row > bottom {
            let rows = self.pos.row - bottom;
            self.pos.row = bottom;
            rows
        } else {
            0
        }
    }

    fn row_clamp(&mut self) {
        if self.pos.row > self.size.rows() - 1 {
            self.pos.row = self.size.rows() - 1;
        }
    }

    fn col_clamp(&mut self) {
        if self.pos.col > self.size.cols() - 1 {
            self.pos.col = self.size.cols() - 1;
        }
    }
}

#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub struct Size {
    pub rows: core::num::NonZeroU16,
    pub cols: core::num::NonZeroU16,
}

impl Size {
    pub fn rows(self) -> u16 {
        self.rows.get()
    }

    pub fn cols(self) -> u16 {
        self.cols.get()
    }
}

#[derive(Copy, Clone, Debug, Default, Eq, PartialEq)]
pub struct Pos {
    pub row: u16,
    pub col: u16,
}

/// Filas máximas por encima del cursor que pueden formar parte del prompt en curso: una (el prompt de dos líneas de
/// powerlevel10k ocupa la del cursor y la anterior). Más de una tomaría la salida de un comando que va pegada al prompt.
const PROMPT_MAX_ARRIBA: usize = 1;

/// Primera fila del bloque del prompt en curso: la línea del cursor y las no vacías de encima, hasta una fila en blanco
/// o `PROMPT_MAX_ARRIBA` filas. Si la línea del cursor está vacía, el bloque es solo esa línea (lo de arriba es salida).
fn inicio_del_prompt(filas: &[crate::row::Row], cursor: usize) -> usize {
    if filas.get(cursor).map_or(true, fila_en_blanco) {
        return cursor;
    }
    let mut b = cursor;
    while b > 0 && cursor - b < PROMPT_MAX_ARRIBA && !fila_en_blanco(&filas[b - 1]) {
        b -= 1;
    }
    b
}

fn fila_en_blanco(fila: &crate::row::Row) -> bool {
    fila.cells_slice().iter().all(|c| *c == crate::Cell::new())
}

/// Una fila cortada o rellenada al ancho `w`; `envuelta` es su marca de continuación.
fn cortar(fila: &crate::row::Row, w: usize, envuelta: bool) -> crate::row::Row {
    let mut celdas: Vec<crate::Cell> = fila.cells_slice().iter().take(w).cloned().collect();
    celdas.resize(w, crate::Cell::new());
    crate::row::Row::from_cells(celdas, envuelta)
}

/// Une las filas envueltas en líneas lógicas (sin el relleno en blanco final de una fila envuelta) y las vuelve a partir
/// al ancho `w`, sin partir un carácter ancho. Las líneas que no están envueltas no se unen con la siguiente.
fn repartir<'a>(filas: impl Iterator<Item = &'a crate::row::Row>, w: usize) -> Vec<crate::row::Row> {
    let mut lineas: Vec<Vec<crate::Cell>> = Vec::new();
    let mut actual: Vec<crate::Cell> = Vec::new();
    for fila in filas {
        let celdas = fila.cells_slice();
        let mut fin = celdas.len();
        if fila.wrapped() {
            while fin > 0 && celdas[fin - 1] == crate::Cell::new() {
                fin -= 1;
            }
        }
        actual.extend_from_slice(&celdas[..fin]);
        if !fila.wrapped() {
            while actual.last().is_some_and(|c| *c == crate::Cell::new()) {
                actual.pop();
            }
            lineas.push(std::mem::take(&mut actual));
        }
    }
    if !actual.is_empty() {
        lineas.push(actual);
    }
    let mut out: Vec<crate::row::Row> = Vec::new();
    for linea in &lineas {
        let mut fila: Vec<crate::Cell> = Vec::with_capacity(w);
        let mut k = 0;
        while k < linea.len() {
            let base_ancha = linea[k].is_wide();
            let con_continuacion = k + 1 < linea.len() && linea[k + 1].is_wide_continuation();
            let (unidad, consumidas): (Vec<crate::Cell>, usize) = if base_ancha && w >= 2 {
                let mut cont = crate::Cell::new();
                cont.set_wide_continuation(true);
                let segunda = if con_continuacion { linea[k + 1].clone() } else { cont };
                (vec![linea[k].clone(), segunda], if con_continuacion { 2 } else { 1 })
            } else if base_ancha {
                (vec![linea[k].clone()], if con_continuacion { 2 } else { 1 })
            } else {
                (vec![linea[k].clone()], 1)
            };
            if fila.len() + unidad.len() > w {
                fila.resize(w, crate::Cell::new());
                out.push(crate::row::Row::from_cells(std::mem::replace(&mut fila, Vec::with_capacity(w)), true));
            }
            fila.extend(unidad);
            k += consumidas;
        }
        fila.resize(w, crate::Cell::new());
        out.push(crate::row::Row::from_cells(fila, false));
    }
    out
}

/// GALGO (reflow): pruebas del reacomodo al cambiar el ancho. Ver PATCH-GALGO.md.
#[cfg(test)]
mod reflow_tests {
    use crate::Parser;
    use core::num::NonZeroU16;

    fn nz(n: u16) -> NonZeroU16 {
        NonZeroU16::new(n).unwrap()
    }

    /// Texto de cada fila (historial y pantalla), sin el relleno final, y si la fila sigue en la siguiente.
    fn filas(p: &Parser) -> Vec<(String, bool)> {
        let g = p.screen().grid();
        let mut out = Vec::new();
        let sb = g.scrollback.as_ref().map(|s| s.rows.iter().collect::<Vec<_>>()).unwrap_or_default();
        for fila in sb.into_iter().chain(g.rows.iter()) {
            let mut t = String::new();
            for c in fila.cells_slice() {
                if c.is_wide_continuation() {
                    continue;
                }
                t.push_str(if c.has_contents() { c.contents() } else { " " });
            }
            out.push((t.trim_end().to_string(), fila.wrapped()));
        }
        out
    }

    /// Filas con contenido, sin los vacíos del final: lo que el usuario lee.
    fn texto(p: &Parser) -> Vec<String> {
        let mut v: Vec<String> = filas(p).into_iter().map(|(t, _)| t).collect();
        while v.last().is_some_and(|t| t.is_empty()) {
            v.pop();
        }
        v
    }

    fn cursor(p: &Parser) -> (u16, u16) {
        p.screen().cursor_position()
    }

    #[test]
    fn ancho_estrecho_y_vuelta_devuelve_el_mismo_texto_y_cursor() {
        let mut p = Parser::new(nz(4), nz(10), 100);
        // El texto va al historial (cuatro saltos): la pantalla visible no se reacomoda, el historial sí.
        p.process(b"abcdefghijklmnopqrstuvwxyz0123456789 fin\r\n\r\n\r\n\r\n");
        let antes = (texto(&p), cursor(&p));
        p.set_size(nz(4), nz(5));
        p.set_size(nz(4), nz(10));
        assert_eq!((texto(&p), cursor(&p)), antes);
        // Un paso intermedio con otro ancho también debe reconstruirse igual al volver.
        p.set_size(nz(4), nz(7));
        p.set_size(nz(4), nz(3));
        p.set_size(nz(4), nz(10));
        assert_eq!((texto(&p), cursor(&p)), antes);
    }

    #[test]
    fn el_cursor_sigue_a_su_posicion_logica_dentro_de_la_linea() {
        let mut p = Parser::new(nz(6), nz(12), 100);
        p.process(b"hola mundo largo para envolver");
        // Cursor a mitad de la segunda fila envuelta.
        p.process(b"\x1b[2;4H");
        let antes = cursor(&p);
        let bajo = |p: &Parser| {
            let (r, c) = cursor(p);
            p.screen().cell(r, c).map(|x| x.contents().to_string())
        };
        let letra = bajo(&p);
        p.set_size(nz(6), nz(6));
        // Dentro de la misma línea lógica: el carácter bajo el cursor sigue siendo el mismo.
        assert_eq!(bajo(&p), letra);
        p.set_size(nz(6), nz(12));
        assert_eq!(cursor(&p), antes);
    }

    #[test]
    fn los_caracteres_anchos_no_se_parten() {
        let texto_cjk = "漢字漢字漢字漢字漢字";
        for ancho in 1..=12u16 {
            let mut p = Parser::new(nz(3), nz(12), 100);
            p.process(format!("{texto_cjk}\r\n\r\n\r\n\r\n").as_bytes());
            let antes = texto(&p);
            p.set_size(nz(3), nz(ancho));
            let g = p.screen().grid();
            let w = usize::from(ancho);
            for fila in g.rows.iter().chain(g.scrollback.as_ref().map(|s| s.rows.iter()).into_iter().flatten()) {
                let celdas = fila.cells_slice();
                for (i, c) in celdas.iter().enumerate() {
                    if c.is_wide() && ancho >= 2 {
                        assert!(i + 1 < w, "un carácter ancho acaba en la última columna (ancho {ancho})");
                        assert!(celdas[i + 1].is_wide_continuation(), "ancho sin continuación (ancho {ancho})");
                    }
                }
            }
            p.set_size(nz(3), nz(12));
            assert_eq!(texto(&p), antes, "ancho {ancho}");
        }
    }

    /// Lo que el shell dibuja en pantalla (su prompt) no se reacomoda al cambiar el ancho: la fila se corta, y no aparecen
    /// filas nuevas que el shell no conoce (eso duplicaba el prompt de zsh con powerlevel10k).
    #[test]
    fn la_pantalla_visible_no_se_reacomoda_al_cambiar_el_ancho() {
        let mut p = Parser::new(nz(3), nz(12), 100);
        // La línea de 14 caracteres ocupa dos filas en ancho 12: la pantalla tiene tres filas con contenido.
        p.process(b"prompt-largo-x\r\n$ ");
        p.set_size(nz(3), nz(6));
        let visibles: Vec<String> = p.screen().grid().rows.iter().map(|f| f.cells_slice().iter().map(|c| c.contents().to_string()).collect::<String>().trim_end().to_string()).collect();
        assert_eq!(visibles.len(), 3, "la pantalla no crece: {visibles:?}");
        assert_eq!(p.screen().grid().rows.len(), 3);
    }

    /// Secuencia sintética en la forma del prompt de powerlevel10k (dos líneas y un segmento a la derecha) y su redibujado
    /// al recibir SIGWINCH (subir el cursor las filas del prompt y borrar hasta el final). Tras una ráfaga de anchos, la
    /// pantalla debe tener un solo prompt. Antes, el reflow de la pantalla dejaba filas viejas y el prompt se repetía.
    #[test]
    fn prompt_de_dos_lineas_con_redibujado_no_se_duplica_en_una_rafaga() {
        let prompt = |p: &mut Parser| {
            // Línea 1: carpeta a la izquierda y un segmento a la derecha, pegado al borde.
            p.process(b"~/proyecto  main \x1b[30Gderecha\r\n");
            // Línea 2: el símbolo del prompt.
            p.process("❯ ".as_bytes());
        };
        let mut p = Parser::new(nz(8), nz(40), 500);
        prompt(&mut p);
        for ancho in [30u16, 26, 22, 18, 14, 40, 22, 40] {
            p.set_size(nz(8), nz(ancho));
            // zsh redibuja su prompt: sube una fila menos que el prompt ocupa (dos), borra hasta el final y lo vuelve a pintar.
            p.process(b"\x1b[1A\x1b[J");
            prompt(&mut p);
        }
        let texto: Vec<String> = texto(&p);
        let prompts = texto.iter().filter(|l| l.contains("❯")).count();
        let segmentos = texto.iter().filter(|l| l.contains("derecha")).count();
        assert_eq!(prompts, 1, "un solo prompt en la pantalla: {texto:?}");
        assert!(segmentos <= 1, "el segmento de la derecha no se repite: {texto:?}");
    }

    /// La salida de un comando (visible) se reacomoda al estrechar y vuelve a juntarse al ensanchar, sin perder texto.
    #[test]
    fn la_salida_visible_se_reajusta_y_vuelve_sin_perder_texto() {
        let mut p = Parser::new(nz(6), nz(24), 100);
        // Salida larga (una línea de 40 caracteres), línea en blanco y el prompt de dos líneas.
        p.process(b"salida-muy-larga-de-un-comando-xxxxxxxx\r\n\r\n~/repo main\r\n\xe2\x9d\xaf ");
        let antes = texto(&p);
        p.set_size(nz(6), nz(10));
        p.set_size(nz(6), nz(24));
        // La salida vuelve igual; el bloque del prompt (la línea del cursor) se corta al estrechar y el shell lo redibuja.
        assert_eq!(texto(&p)[..3], antes[..3], "la salida vuelve igual");
        assert!(texto(&p).iter().any(|l| l.starts_with("~/repo")), "{:?}", texto(&p));
    }

    /// El bloque del prompt (la línea del cursor y las no vacías de encima, hasta una línea en blanco) no se reacomoda:
    /// se corta al ancho nuevo, y el shell lo redibuja.
    #[test]
    fn el_bloque_del_prompt_no_se_reacomoda() {
        let mut p = Parser::new(nz(6), nz(24), 100);
        p.process(b"salida\r\n\r\nprompt-de-dos-lineas\r\n\xe2\x9d\xaf ");
        p.set_size(nz(6), nz(10));
        let visibles: Vec<String> = p.screen().grid().rows.iter().map(|f| f.cells_slice().iter().map(|c| c.contents().to_string()).collect::<String>().trim_end().to_string()).collect();
        assert_eq!(visibles.len(), 6, "{visibles:?}");
        assert_eq!(visibles[2], "prompt-de-", "el bloque se corta, no se reparte: {visibles:?}");
        assert_eq!(visibles[3], "❯", "{visibles:?}");
    }

    /// Al crecer el alto, la región de desplazamiento ocupa la pantalla nueva: una línea escrita abajo se ve, y las filas
    /// añadidas no quedan fuera de la región (vim tras redimensionar no pintaba sus últimas filas).
    #[test]
    fn al_crecer_el_alto_la_region_de_desplazamiento_es_la_pantalla_nueva() {
        let mut p = Parser::new(nz(4), nz(10), 0);
        p.process(b"\x1b[1;4r");
        p.set_size(nz(8), nz(10));
        assert_eq!(p.screen().grid().scroll_bottom, 7, "la región cubre las ocho filas");
        p.process(b"\x1b[8;1Hultima");
        let fila: String = p.screen().grid().rows[7].cells_slice().iter().map(|c| c.contents().to_string()).collect::<String>();
        assert!(fila.starts_with("ultima"), "la última fila se pinta: {fila:?}");
    }

    /// Pantalla alternativa (vim): al crecer, las filas nuevas se pintan y se ven.
    #[test]
    fn pantalla_alternativa_al_crecer_pinta_las_filas_nuevas() {
        let mut p = Parser::new(nz(24), nz(20), 0);
        p.process(b"\x1b[?1049h");
        for n in 1..=24 {
            p.process(format!("\x1b[{n};1Hfila{n:02}").as_bytes());
        }
        p.set_size(nz(40), nz(20));
        p.process(b"\x1b[30;1Hnueva30");
        let g = p.screen().grid();
        assert_eq!(g.rows.len(), 40, "la cuadrícula tiene las 40 filas");
        let texto_30: String = g.rows[29].cells_slice().iter().map(|c| c.contents().to_string()).collect();
        assert!(texto_30.starts_with("nueva30"), "{texto_30:?}");
    }

    /// Pantalla alternativa: al estrechar solo el ancho (las filas no cambian), las filas se siguen pintando.
    #[test]
    fn pantalla_alternativa_al_estrechar_conserva_las_filas() {
        let mut p = Parser::new(nz(40), nz(140), 0);
        p.process(b"\x1b[?1049h");
        for n in 1..=40 {
            p.process(format!("\x1b[{n};1Hfila{n:02}").as_bytes());
        }
        p.set_size(nz(40), nz(100));
        let g = p.screen().grid();
        let texto_40: String = g.rows[39].cells_slice().iter().map(|c| c.contents().to_string()).collect();
        assert!(texto_40.starts_with("fila40"), "{texto_40:?}");
        let texto_35: String = g.rows[34].cells_slice().iter().map(|c| c.contents().to_string()).collect();
        assert!(texto_35.starts_with("fila35"), "{texto_35:?}");
    }

    /// Pantalla alternativa: el redibujado completo tras estrechar (borrar y repintar) deja las 40 filas visibles.
    #[test]
    fn pantalla_alternativa_redibujada_tras_estrechar_muestra_todas_las_filas() {
        let mut p = Parser::new(nz(40), nz(140), 0);
        p.process(b"\x1b[?1049h\x1b[H\x1b[2J");
        p.set_size(nz(40), nz(100));
        let mut dibujo = String::from("\x1b[H\x1b[2J");
        for n in 1..=40 {
            dibujo.push_str(&format!("\x1b[{n};1Hlinea{n:02}"));
        }
        p.process(dibujo.as_bytes());
        let texto = p.screen().contents();
        assert!(texto.contains("linea40"), "la fila 40 se ve: {:?}", texto.lines().count());
    }

    #[test]
    fn los_emoji_tambien_son_anchos() {
        let mut p = Parser::new(nz(4), nz(8), 100);
        p.process("😀a😀b😀c😀d\r\n\r\n\r\n\r\n".as_bytes());
        let antes = texto(&p);
        p.set_size(nz(4), nz(3));
        p.set_size(nz(4), nz(8));
        assert_eq!(texto(&p), antes);
    }

    #[test]
    fn el_historial_lleno_se_reacomoda_y_vuelve_igual() {
        let mut p = Parser::new(nz(10), nz(80), 2000);
        let mut bytes = Vec::new();
        for n in 0..300 {
            bytes.extend_from_slice(format!("línea {n} con bastante texto para que envuelva en la pantalla de ochenta columnas y algo más\r\n").as_bytes());
        }
        // Diez saltos más: la pantalla queda vacía y todo el texto está en el historial.
        bytes.extend_from_slice(&b"\r\n".repeat(10));
        p.process(&bytes);
        let antes = texto(&p);
        assert!(antes.len() > 290, "el historial tiene que estar lleno");
        p.set_size(nz(10), nz(30));
        assert_eq!(texto(&p).join("\n").replace('\n', "").len(), antes.join("").len(), "mismo texto total");
        p.set_size(nz(10), nz(80));
        assert_eq!(texto(&p), antes);
    }

    #[test]
    fn el_historial_del_tope_respeta_la_capacidad() {
        let mut p = Parser::new(nz(4), nz(40), 50);
        let mut bytes = Vec::new();
        for n in 0..200 {
            bytes.extend_from_slice(format!("fila {n:03} relleno relleno relleno relleno\r\n").as_bytes());
        }
        p.process(&bytes);
        p.set_size(nz(4), nz(12));
        p.set_size(nz(4), nz(40));
        assert!(p.screen().grid().scrollback.as_ref().unwrap().rows.len() <= 50, "no más filas que la capacidad");
    }

    #[test]
    fn el_sgr_se_conserva_al_reacomodar() {
        let mut p = Parser::new(nz(4), nz(10), 100);
        p.process(b"\x1b[1;31mROJOROJOROJO\x1b[0m fin");
        p.set_size(nz(4), nz(4));
        p.set_size(nz(4), nz(10));
        let c = p.screen().cell(0, 0).unwrap();
        assert_eq!(c.contents(), "R");
        assert!(c.bold());
        assert_eq!(c.fgcolor(), crate::Color::Idx(1));
    }

    #[test]
    fn la_pantalla_alternativa_no_se_reacomoda() {
        let mut p = Parser::new(nz(3), nz(10), 100);
        p.process(b"\x1b[?1049habcdefghijklmnopqrstuvwxyz");
        p.set_size(nz(3), nz(4));
        // Sin reacomodo: cada línea se corta al ancho nuevo, sin envolver en la siguiente fila.
        assert_eq!(p.screen().cell(0, 0).unwrap().contents(), "a");
        assert_eq!(p.screen().cell(0, 3).unwrap().contents(), "d");
        // La fila siguiente empieza donde terminaba su línea original: se corta, no se reacomoda.
        assert_eq!(p.screen().cell(1, 0).unwrap().contents(), "k");
        p.set_size(nz(3), nz(10));
        p.process(b"\x1b[?1049l");
    }

    /// Ida y vuelta por todos los anchos con texto mezclado (ASCII, CJK, emoji, SGR) y el cursor al final.
    #[test]
    fn ida_y_vuelta_en_todos_los_anchos() {
        let base = "uno 漢字 dos😀tres 四五六七八九十 cuatro\x1b[31m rojo 漢\x1b[0m fin";
        let mut p = Parser::new(nz(6), nz(24), 500);
        for n in 0..12 {
            p.process(format!("{base} {n}\r\n").as_bytes());
        }
        // El contenido va al historial: la pantalla visible queda vacía y se mide solo el historial.
        p.process(&b"\r\n".repeat(6));
        // Cursor al final, como en un prompt. Con el cursor más arriba y mucho contenido debajo no cabe en la
        // pantalla: ver PATCH-GALGO.md (límite del reflow).
        let antes = (texto(&p), cursor(&p));
        for ancho in (2..=40u16).rev() {
            p.set_size(nz(6), nz(ancho));
        }
        for ancho in 2..=40u16 {
            p.set_size(nz(6), nz(ancho));
            p.set_size(nz(6), nz(24));
            assert_eq!((texto(&p), cursor(&p)), antes, "ancho intermedio {ancho}");
        }
    }

    #[test]
    fn cambiar_solo_el_alto_no_altera_el_contenido() {
        let mut p = Parser::new(nz(5), nz(12), 100);
        p.process(b"uno dos tres cuatro cinco seis siete ocho nueve diez");
        let antes = filas(&p);
        p.set_size(nz(8), nz(12));
        let despues: Vec<String> = filas(&p).into_iter().map(|(t, _)| t).collect();
        assert_eq!(despues.iter().filter(|t| !t.is_empty()).cloned().collect::<Vec<_>>(), antes.iter().map(|(t, _)| t.clone()).filter(|t| !t.is_empty()).collect::<Vec<_>>());
    }

    /// Rendimiento (no es una prueba de corrección): historial lleno y arrastre de divisor, ancho que va y vuelve.
    /// Se ejecuta con `cargo test -p vt100 reflow_rendimiento -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn reflow_rendimiento() {
        let mut p = Parser::new(nz(40), nz(200), 2000);
        let mut bytes = Vec::new();
        for n in 0..4000 {
            bytes.extend_from_slice(format!("{n:05} {}\r\n", "x".repeat(180 + n % 40)).as_bytes());
        }
        p.process(&bytes);
        let mut tiempos = Vec::new();
        for paso in 0..200u16 {
            let ancho = if paso % 2 == 0 { 120 } else { 200 };
            let t0 = std::time::Instant::now();
            p.set_size(nz(40), nz(ancho));
            tiempos.push(t0.elapsed());
        }
        tiempos.sort();
        let mediana = tiempos[tiempos.len() / 2];
        let max = tiempos[tiempos.len() - 1];
        println!("reflow historial 2000 filas x ancho 200<->120: mediana {:?}, máximo {:?} (200 cambios)", mediana, max);
    }
}

#[cfg(test)]
mod historia_tests {
    use crate::Parser;
    use core::num::NonZeroU16;

    fn nz(n: u16) -> NonZeroU16 {
        NonZeroU16::new(n).unwrap()
    }

    /// Texto de la fila absoluta `abs` (del historial), leída por el desplazamiento como hace el daemon.
    fn fila_abs(p: &mut Parser, abs: u64) -> String {
        let (total, _) = p.screen().historia();
        let k = (total - abs) as usize;
        p.screen_mut().set_scrollback(k);
        let t = p.screen().contents_between(0, 0, 0, 20);
        p.screen_mut().set_scrollback(0);
        t.trim_end().to_string()
    }

    #[test]
    fn el_indice_absoluto_sigue_a_cada_linea_aunque_el_historial_se_llene() {
        let mut p = Parser::new(nz(3), nz(20), 5);
        for i in 0..4 {
            p.process(format!("l{i}\r\n").as_bytes());
        }
        // l0, l1 subieron al historial; la pantalla es l2, l3 y el prompt vacío.
        assert_eq!(p.screen().historia(), (2, 0));
        assert_eq!(fila_abs(&mut p, 0), "l0");
        assert_eq!(fila_abs(&mut p, 1), "l1");
        for i in 4..20 {
            p.process(format!("l{i}\r\n").as_bytes());
        }
        // El historial (5) ya descartó lo antiguo, pero cada fila conserva su índice: la absoluta n es «ln».
        let (total, epoca) = p.screen().historia();
        assert_eq!((total, epoca), (18, 0));
        assert_eq!(p.screen().scrollback_len(), 5);
        for abs in total - 5..total {
            assert_eq!(fila_abs(&mut p, abs), format!("l{abs}"));
        }
    }

    #[test]
    fn crecer_de_alto_devuelve_filas_y_el_reflow_o_borrar_cambian_la_epoca() {
        let mut p = Parser::new(nz(3), nz(20), 50);
        for i in 0..10 {
            p.process(format!("l{i}\r\n").as_bytes());
        }
        assert_eq!(p.screen().historia(), (8, 0));
        // Dos filas bajan del historial a la pantalla: el índice baja con ellas, y las que quedan no cambian.
        p.set_size(nz(5), nz(20));
        assert_eq!(p.screen().historia(), (6, 0));
        assert_eq!(fila_abs(&mut p, 5), "l5");
        p.set_size(nz(5), nz(12));
        assert_eq!(p.screen().historia().1, 1, "el reflow reescribe el historial");
        p.process(b"\x1b[3J");
        assert_eq!(p.screen().historia(), (0, 2), "borrar el historial empieza de cero");
    }
}
