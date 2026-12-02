//! Plazos: una tarea o pregunta que no avanza no espera para siempre. Pasado el plazo, quien la pidió se entera una vez y
//! puede reintentarla o cancelarla. Sin entregar (`PLAZO_ENTREGA_SECS`) y sin señal del agente (`PLAZO_SENAL_SECS`).
//! Los plazos se cambian con `GALGO_PLAZO_ENTREGA_SECS` y `GALGO_PLAZO_SENAL_SECS`.
use super::*;

/// Sin entregar: lo que se pidió y no ha llegado a su destinatario.
pub const PLAZO_ENTREGA_SECS: u64 = 180;
/// Sin señal: en curso (o preguntada y ya recogida) sin que su destinatario dé señal.
pub const PLAZO_SENAL_SECS: u64 = 900;

impl State {
    pub fn plazo_entrega(&self) -> u64 {
        self.plazo_entrega_override.unwrap_or(PLAZO_ENTREGA_SECS)
    }

    pub fn plazo_senal(&self) -> u64 {
        self.plazo_senal_override.unwrap_or(PLAZO_SENAL_SECS)
    }

    /// Revisa los plazos y avisa, una vez por plazo, a quien pidió lo que se ha quedado parado.
    pub fn vencer_plazos(&mut self, ahora: u64) {
        let (entrega, senal) = (self.plazo_entrega(), self.plazo_senal());
        let mut avisos: Vec<(u32, u32, String, String)> = Vec::new(); // (a quién, de quién, clave, texto)

        for t in self.tasks.iter().filter(|t| t.status.abierta()) {
            let clave = format!("tarea:{}", t.id);
            if self.avisados.contains(&clave) || !self.panes.contains_key(&t.from) {
                continue;
            }
            // Un agente orquestado que aún arranca no cuenta: su plazo empieza cuando da su primer aviso.
            if t.status == TaskStatus::Pendiente && self.panes.get(&t.to).is_some_and(|p| p.orquestador && !p.hooked) {
                continue;
            }
            let texto = match t.status {
                TaskStatus::Pendiente => {
                    (ahora.saturating_sub(t.created_unix) >= entrega).then(|| {
                        format!("la tarea #{} a {} sigue sin entregar desde hace {} min. Reinténtala o cancélala: galgo_plazo (tarea, {}, reintentar|cancelar)", t.id, t.to_name, entrega / 60, t.id)
                    })
                }
                TaskStatus::Entregada | TaskStatus::EnCurso | TaskStatus::Bloqueada => {
                    let desde = *self.entrega_desde.entry(t.id).or_insert(ahora);
                    let senal_del_agente = self.senal.get(&t.to).copied().unwrap_or(0);
                    (ahora.saturating_sub(desde.max(senal_del_agente)) >= senal).then(|| {
                        format!("la tarea #{} a {} no tiene señal de su agente desde hace {} min. Reinténtala o cancélala: galgo_plazo (tarea, {}, reintentar|cancelar)", t.id, t.to_name, senal / 60, t.id)
                    })
                }
                _ => None,
            };
            if let Some(texto) = texto {
                avisos.push((t.from, t.to, clave, texto));
            }
        }

        for (id, p) in self.preguntas.iter().filter(|(_, p)| p.respuesta.is_none()) {
            let clave = format!("pregunta:{id}");
            if self.avisados.contains(&clave) || !self.panes.contains_key(&p.from) {
                continue;
            }
            let Some(destino) = self.panes.get(&p.to) else { continue };
            let sin_recoger = destino.inbox.iter().any(|m| m.id == p.msg && !m.acked);
            let texto = if sin_recoger {
                (ahora.saturating_sub(p.creada_unix) >= entrega).then(|| {
                    format!("la pregunta #{id} a {} sigue sin entregar desde hace {} min. Reinténtala o cancélala: galgo_plazo (pregunta, {id}, reintentar|cancelar)", destino.name, entrega / 60)
                })
            } else {
                // Recogida y sin respuesta: el plazo corto (3 min). Una pregunta a un agente ocupado no puede esperar 15 min.
                let senal_del_agente = self.senal.get(&p.to).copied().unwrap_or(0);
                (ahora.saturating_sub(p.creada_unix.max(senal_del_agente)) >= entrega).then(|| {
                    format!("la pregunta #{id} a {} no tiene respuesta desde hace {} min. Reinténtala o cancélala: galgo_plazo (pregunta, {id}, reintentar|cancelar)", destino.name, entrega / 60)
                })
            };
            if let Some(texto) = texto {
                avisos.push((p.from, p.to, clave, texto));
            }
        }

        for (a, de, clave, texto) in avisos {
            self.avisados.insert(clave);
            self.push(a, de, "plazo", texto);
        }
    }

    /// Quien pidió una tarea o pregunta la reintenta (vuelve a entregarla) o la cancela. Solo lo puede hacer quien la pidió.
    pub fn accion_plazo(&mut self, sender: u32, kind: &str, id: u64, accion: &str) -> Result<Value> {
        if !matches!(accion, "reintentar" | "cancelar") {
            bail!("acción desconocida {accion:?} (reintentar o cancelar)");
        }
        let ahora = unix_ahora();
        match kind {
            "tarea" => {
                let idx = self.tasks.iter().position(|t| t.id == id).ok_or_else(|| anyhow!("no hay una tarea #{id}"))?;
                let t = &self.tasks[idx];
                if t.from != sender {
                    bail!("solo quien pidió la tarea #{id} puede reintentarla o cancelarla");
                }
                if !t.status.abierta() {
                    bail!("la tarea #{id} ya está cerrada");
                }
                let (to, de_nombre) = (t.to, t.from_name.clone());
                // Un agente de pull (PI, OpenCode) no recibe avisos que abran un turno: la cancelación se le pide retirar.
                let pull = self.panes.get(&to).is_some_and(|p| p.es_pi || p.es_opencode);
                let t = &mut self.tasks[idx];
                if accion == "reintentar" {
                    t.status = TaskStatus::Pendiente;
                    t.created_unix = ahora;
                } else {
                    t.status = TaskStatus::Fallida;
                    t.summary = Some(format!("cancelada por {de_nombre}"));
                    let from = t.from;
                    if pull {
                        self.retirar.entry(to).or_default().push(id);
                    } else {
                        self.push(to, from, "mensaje", format!("la tarea #{id} fue cancelada por {de_nombre}"));
                    }
                }
                self.entrega_desde.remove(&id);
                self.avisados.remove(&format!("tarea:{id}"));
                self.touch();
                Ok(json!({ "id": id, "accion": accion }))
            }
            "pregunta" => {
                let p = self.preguntas.get(&id).cloned().ok_or_else(|| anyhow!("no hay una pregunta #{id}"))?;
                if p.from != sender {
                    bail!("solo quien preguntó la #{id} puede reintentarla o cancelarla");
                }
                if p.respuesta.is_some() {
                    bail!("la pregunta #{id} ya tiene respuesta");
                }
                if accion == "reintentar" {
                    let msg = self.push(p.to, p.from, "pregunta", format!("#{id}: {} · responde con galgo_reply {id}", p.texto));
                    let q = self.preguntas.get_mut(&id).unwrap();
                    q.msg = msg;
                    q.creada_unix = ahora;
                } else {
                    self.preguntas.get_mut(&id).unwrap().respuesta = Some("(cancelada por quien preguntó)".into());
                    // Si aún no la ha recogido, ya no se le entrega: se da por leída.
                    if let Some(dest) = self.panes.get_mut(&p.to) {
                        for m in dest.inbox.iter_mut().filter(|m| m.id == p.msg) {
                            m.acked = true;
                        }
                    }
                    let de = self.panes.get(&p.from).map(|x| x.name.clone()).unwrap_or_default();
                    let pull = self.panes.get(&p.to).is_some_and(|x| x.es_pi || x.es_opencode);
                    if !pull {
                        self.push(p.to, p.from, "mensaje", format!("la pregunta #{id} fue cancelada por {de}"));
                    }
                }
                self.avisados.remove(&format!("pregunta:{id}"));
                self.touch();
                Ok(json!({ "id": id, "accion": accion }))
            }
            otro => bail!("tipo desconocido {otro:?} (tarea o pregunta)"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::fallos_orquestacion_tests::{rt, vivo};
    use super::super::tests_fantasmas::daemon_con;
    use super::super::*;

    fn con_plazos(st: &mut State) {
        st.plazo_entrega_override = Some(180);
        st.plazo_senal_override = Some(900);
    }

    /// Una tarea sin entregar avisa a quien la pidió una sola vez, al vencer su plazo; reintentarla reinicia el plazo.
    #[test]
    fn tarea_sin_entregar_avisa_una_vez_y_se_reintenta() {
        let r = rt();
        let mut st = State { epoch: 0, ..State::default() };
        con_plazos(&mut st);
        let _w = vivo(&mut st, 1, "w", true, Status::Working);
        let _jefe = vivo(&mut st, 2, "jefe", true, Status::Idle);
        st.panes.get_mut(&1).unwrap().workspace = Some("p".into());
        st.panes.get_mut(&2).unwrap().workspace = Some("p".into());
        let d = daemon_con(st);
        r.block_on(d.handle(Some(2), Request::Delegate { to: "1".into(), task: "x".into(), context: None })).unwrap();
        let creada = d.state.lock().unwrap().tasks[0].created_unix;
        {
            let mut st = d.state.lock().unwrap();
            st.vencer_plazos(creada + 100);
            assert!(!st.panes[&2].inbox.iter().any(|m| m.kind == "plazo"), "antes del plazo, nada");
            st.vencer_plazos(creada + 200);
            st.vencer_plazos(creada + 400);
            assert_eq!(st.panes[&2].inbox.iter().filter(|m| m.kind == "plazo").count(), 1, "un solo aviso");
        }
        let v = d.state.lock().unwrap().accion_plazo(2, "tarea", 1, "reintentar").unwrap();
        assert_eq!(v["accion"], "reintentar");
        let st = d.state.lock().unwrap();
        assert_eq!(st.tasks[0].status, TaskStatus::Pendiente);
        assert!(!st.avisados.contains("tarea:1"), "al reintentar, puede volver a avisar");
    }

    /// Un agente orquestado que aún arranca: su tarea figura como «iniciando» y su plazo no corre; con su primer aviso, sí.
    #[test]
    fn el_plazo_no_corre_mientras_el_agente_arranca() {
        let r = rt();
        let mut st = State { epoch: 0, ..State::default() };
        con_plazos(&mut st);
        let _w = vivo(&mut st, 1, "w", false, Status::Idle);
        st.panes.get_mut(&1).unwrap().orquestador = true;
        let _jefe = vivo(&mut st, 2, "jefe", true, Status::Idle);
        st.panes.get_mut(&1).unwrap().workspace = Some("p".into());
        st.panes.get_mut(&2).unwrap().workspace = Some("p".into());
        let d = daemon_con(st);
        r.block_on(d.handle(Some(2), Request::Delegate { to: "1".into(), task: "x".into(), context: None })).unwrap();
        let creada = d.state.lock().unwrap().tasks[0].created_unix;
        let listado = r.block_on(d.handle(Some(2), Request::Tasks { pane: None })).unwrap();
        assert_eq!(listado[0]["iniciando"], true, "{listado}");
        {
            let mut st = d.state.lock().unwrap();
            st.vencer_plazos(creada + 10_000);
            assert!(!st.panes[&2].inbox.iter().any(|m| m.kind == "plazo"), "arrancando, el plazo no corre");
            st.panes.get_mut(&1).unwrap().hooked = true;
            st.vencer_plazos(creada + 10_000);
            assert!(st.panes[&2].inbox.iter().any(|m| m.kind == "plazo"), "con su primer aviso, el plazo corre");
        }
    }

    /// Solo quien pidió la tarea la puede cancelar; cancelada queda fallida y quien la recibe se entera.
    #[test]
    fn solo_quien_pidio_cancela() {
        let r = rt();
        let mut st = State { epoch: 0, ..State::default() };
        con_plazos(&mut st);
        let _w = vivo(&mut st, 1, "w", true, Status::Working);
        let _jefe = vivo(&mut st, 2, "jefe", true, Status::Idle);
        st.panes.get_mut(&1).unwrap().workspace = Some("p".into());
        st.panes.get_mut(&2).unwrap().workspace = Some("p".into());
        let d = daemon_con(st);
        r.block_on(d.handle(Some(2), Request::Delegate { to: "1".into(), task: "x".into(), context: None })).unwrap();
        assert!(d.state.lock().unwrap().accion_plazo(1, "tarea", 1, "cancelar").is_err(), "el receptor no cancela");
        d.state.lock().unwrap().accion_plazo(2, "tarea", 1, "cancelar").unwrap();
        let st = d.state.lock().unwrap();
        assert_eq!(st.tasks[0].status, TaskStatus::Fallida);
        assert!(st.panes[&1].inbox.iter().any(|m| m.summary.contains("fue cancelada")));
    }

    /// Una pregunta sin respuesta avisa a quien preguntó; cancelarla la cierra con un aviso al destinatario.
    #[test]
    fn pregunta_sin_respuesta_avisa_y_se_cancela() {
        let mut st = State { epoch: 0, ..State::default() };
        con_plazos(&mut st);
        let _a = vivo(&mut st, 1, "a", true, Status::Working);
        let _b = vivo(&mut st, 2, "b", true, Status::Idle);
        st.panes.get_mut(&1).unwrap().workspace = Some("p".into());
        st.panes.get_mut(&2).unwrap().workspace = Some("p".into());
        st.next_pregunta = 0;
        let ahora = unix_ahora();
        let msg = st.push(2, 1, "pregunta", "#1: ¿qué?".into());
        st.preguntas.insert(1, Pregunta { from: 1, to: 2, texto: "¿qué?".into(), respuesta: None, creada_unix: ahora, msg });
        // Sin recoger: al vencer el plazo de entrega, avisa a quien preguntó.
        st.vencer_plazos(ahora + 200);
        assert!(st.panes[&1].inbox.iter().any(|m| m.summary.contains("sin entregar")), "aviso de entrega");
        // Cancelar: se cierra y el destinatario lo sabe.
        st.accion_plazo(1, "pregunta", 1, "cancelar").unwrap();
        assert!(st.preguntas[&1].respuesta.is_some());
        assert!(st.panes[&2].inbox.iter().any(|m| m.summary.contains("fue cancelada")));
        assert!(st.accion_plazo(1, "pregunta", 1, "reintentar").is_err(), "ya contestada (cancelada) no se reintenta");
    }
}
