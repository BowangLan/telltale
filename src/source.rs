//! Widgets own live sources. The registry only holds weak references so the last
//! subscriber leaving cancels the task, including on config reload or window close.

use std::collections::HashMap;

use gpui::{App, Context, Entity, EventEmitter, Global, Task, WeakEntity, prelude::*};

use crate::{
    config::SourceConfig,
    runner::{self, Reading},
    sample::Sample,
};

#[derive(Default)]
pub struct Sources(HashMap<String, WeakEntity<Source>>);
impl Global for Sources {}

impl Sources {
    /// Read the cache without acquiring a source or starting a new command.
    pub fn latest(id: &str, cx: &App) -> Option<Sample> {
        let live = cx.global::<Sources>().0.get(id)?.upgrade()?;
        live.read(cx).latest.clone()
    }
}

pub struct Source {
    config: SourceConfig,
    pub latest: Option<Sample>,
    _task: Option<Task<()>>,
}

impl EventEmitter<Sample> for Source {}

impl Source {
    /// Data supplied by a publisher never starts a command or joins a named source.
    pub fn external(format: crate::config::Format, cx: &mut App) -> Entity<Self> {
        cx.new(|_| Self {
            config: SourceConfig {
                format,
                ..Default::default()
            },
            latest: None,
            _task: None,
        })
    }

    pub fn acquire(config: SourceConfig, cx: &mut App) -> Entity<Self> {
        if config.id.is_empty() {
            return cx.new(|cx| Self::new(config, cx));
        }
        let sources = &cx.global::<Sources>().0;
        if let Some(live) = sources.get(&config.id).and_then(WeakEntity::upgrade)
            && live.read(cx).config == config
        {
            return live;
        }
        let id = config.id.clone();
        let source = cx.new(|cx| Self::new(config, cx));
        let sources = &mut cx.global_mut::<Sources>().0;
        sources.retain(|_, source| source.upgrade().is_some());
        sources.insert(id, source.downgrade());
        source
    }

    fn new(config: SourceConfig, cx: &mut Context<Self>) -> Self {
        let run = config.clone();
        let task = cx.spawn(async move |this, cx| {
            runner::run(&run.command, run.interval, run.stream, |reading| {
                this.update(cx, |source, cx| source.publish(reading, cx))
                    .ok();
            })
            .await;
        });
        Self {
            config,
            latest: None,
            _task: Some(task),
        }
    }

    pub(crate) fn publish(&mut self, reading: Reading, cx: &mut Context<Self>) {
        let sample = Sample::decode(self.config.format, reading);
        self.latest = Some(sample.clone());
        cx.emit(sample);
    }
}

#[cfg(all(test, feature = "snapshot"))]
mod tests {
    use super::*;

    #[gpui::test]
    fn sharing_tracks_config_and_ends_with_the_last_consumer(cx: &mut gpui::TestAppContext) {
        let weak = cx.update(|cx| {
            cx.set_global(Sources::default());
            let mut spec = SourceConfig {
                id: "one".into(),
                command: "echo 1".into(),
                interval: 0.0,
                stream: false,
                format: crate::config::Format::Text,
            };
            let first = Source::acquire(spec.clone(), cx);
            let second = Source::acquire(spec.clone(), cx);
            assert_eq!(first.entity_id(), second.entity_id());
            let weak = first.downgrade();
            drop(first);
            assert!(weak.upgrade().is_some());
            drop(second);

            let old = Source::acquire(spec.clone(), cx);
            spec.command = "echo 2".into();
            let changed = Source::acquire(spec.clone(), cx);
            assert_ne!(old.entity_id(), changed.entity_id());
            spec.id.clear();
            let a = Source::acquire(spec.clone(), cx);
            let b = Source::acquire(spec, cx);
            assert_ne!(a.entity_id(), b.entity_id());
            weak
        });
        // GPUI releases entities after the outer update flushes its effects.
        assert!(weak.upgrade().is_none());
    }
}
