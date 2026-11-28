//! The Cap'n Proto side of the service (contract ../contract/files.capnp): FileService, the
//! bootstrap capability of the service's socket. Every request that touches the disk runs on a
//! blocking thread; the event loop only passes messages.

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use capnp_rpc::{RpcSystem, rpc_twoparty_capnp, twoparty};
use futures::AsyncReadExt;
use tokio_util::compat::TokioAsyncReadCompatExt;

use crate::files_capnp::{TransferMode, file_service, result};
use crate::subscription::{Cancel, Handle};
use crate::{Context, bookmarks, entry, ops, system, trash, watch};

fn text(reader: capnp::Result<capnp::text::Reader>) -> capnp::Result<String> {
    Ok(reader?.to_string()?)
}

fn paths(reader: capnp::Result<capnp::text_list::Reader>) -> capnp::Result<Vec<PathBuf>> {
    reader?.iter().map(|t| Ok(PathBuf::from(t?.to_string()?))).collect()
}

/// Only absolute paths reach the disk
fn absolute(path: String) -> Result<PathBuf, capnp::Error> {
    let path = PathBuf::from(path);
    if path.is_absolute() { Ok(path) } else { Err(capnp::Error::failed(format!("not an absolute path: {}", path.display()))) }
}

fn write_result(mut b: result::Builder, outcome: &Result<(), String>) {
    match outcome {
        Ok(()) => b.set_ok(true),
        Err(message) => {
            b.set_ok(false);
            b.set_message(message);
        }
    }
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T, capnp::Error> {
    tokio::task::spawn_blocking(work).await.map_err(|e| capnp::Error::failed(e.to_string()))
}

pub struct Service {
    context: Arc<Context>,
}

impl Service {
    pub fn client(context: Arc<Context>) -> file_service::Client {
        capnp_rpc::new_client(Service { context })
    }
}

impl file_service::Server for Service {
    async fn info(self: Rc<Self>, _: file_service::InfoParams, mut results: file_service::InfoResults) -> Result<(), capnp::Error> {
        let mut r = results.get();
        r.set_home_path(self.context.special.home.to_string_lossy().as_ref());
        r.set_service_version(env!("CARGO_PKG_VERSION"));
        Ok(())
    }

    async fn places(self: Rc<Self>, _: file_service::PlacesParams, mut results: file_service::PlacesResults) -> Result<(), capnp::Error> {
        let context = self.context.clone();
        let state = blocking(move || bookmarks::read(&bookmarks::file(), &context.special)).await?;
        let mut list = results.get().init_places(state.places.len() as u32);
        for (i, place) in state.places.iter().enumerate() {
            let mut p = list.reborrow().get(i as u32);
            p.set_name(&place.name);
            p.set_path(&place.path);
            p.set_icon_name(&place.icon_name);
            p.set_kind(place.kind);
            p.set_hidden(place.hidden);
        }
        Ok(())
    }

    async fn drives(self: Rc<Self>, _: file_service::DrivesParams, mut results: file_service::DrivesResults) -> Result<(), capnp::Error> {
        let drives = blocking(system::drives).await?;
        let mut list = results.get().init_drives(drives.len() as u32);
        for (i, drive) in drives.iter().enumerate() {
            let mut d = list.reborrow().get(i as u32);
            d.set_name(&drive.name);
            d.set_mount_point(&drive.mount_point);
            d.set_device(&drive.device);
            d.set_fs_type(&drive.fs_type);
            d.set_total(drive.total);
            d.set_free(drive.free);
            d.set_removable(drive.removable);
            d.set_is_root(drive.is_root);
        }
        Ok(())
    }

    async fn recent(self: Rc<Self>, params: file_service::RecentParams, mut results: file_service::RecentResults) -> Result<(), capnp::Error> {
        let limit = params.get()?.get_limit().clamp(1, 500) as usize;
        let context = self.context.clone();
        let entries = blocking(move || system::recent(limit, &context)).await?;
        let mut list = results.get().init_entries(entries.len() as u32);
        for (i, e) in entries.iter().enumerate() {
            entry::write(list.reborrow().get(i as u32), e);
        }
        Ok(())
    }

    async fn stat(self: Rc<Self>, params: file_service::StatParams, mut results: file_service::StatResults) -> Result<(), capnp::Error> {
        let path = absolute(text(params.get()?.get_path())?)?;
        let context = self.context.clone();
        let found = blocking(move || entry::stat_path(&path, &context.special, &context.mime)).await?;
        match found {
            Some(e) => {
                entry::write(results.get().init_entry(), &e);
                write_result(results.get().init_result(), &Ok(()));
            }
            None => write_result(results.get().init_result(), &Err("It is not there".into())),
        }
        Ok(())
    }

    async fn watch_directory(
        self: Rc<Self>,
        params: file_service::WatchDirectoryParams,
        mut results: file_service::WatchDirectoryResults,
    ) -> Result<(), capnp::Error> {
        let params = params.get()?;
        let path = absolute(text(params.get_path())?)?;
        let cancel = Cancel::new();
        watch::watch_directory(path, params.get_listener()?, self.context.clone(), cancel.clone());
        results.get().set_subscription(Handle::client(cancel));
        Ok(())
    }

    async fn search(self: Rc<Self>, params: file_service::SearchParams, mut results: file_service::SearchResults) -> Result<(), capnp::Error> {
        let params = params.get()?;
        let path = absolute(text(params.get_path())?)?;
        let cancel = Cancel::new();
        watch::search(path, text(params.get_query())?, params.get_listener()?, self.context.clone(), cancel.clone());
        results.get().set_subscription(Handle::client(cancel));
        Ok(())
    }

    async fn create_folder(
        self: Rc<Self>,
        params: file_service::CreateFolderParams,
        mut results: file_service::CreateFolderResults,
    ) -> Result<(), capnp::Error> {
        let params = params.get()?;
        let parent = absolute(text(params.get_parent())?)?;
        let base = text(params.get_base_name())?;
        let created = blocking(move || ops::create_folder(&parent, &base)).await?;
        match created {
            Ok(name) => {
                results.get().set_name(&name);
                write_result(results.get().init_result(), &Ok(()));
            }
            Err(message) => write_result(results.get().init_result(), &Err(message)),
        }
        Ok(())
    }

    async fn rename(self: Rc<Self>, params: file_service::RenameParams, mut results: file_service::RenameResults) -> Result<(), capnp::Error> {
        let params = params.get()?;
        let parent = absolute(text(params.get_parent())?)?;
        let (old_name, new_name) = (text(params.get_old_name())?, text(params.get_new_name())?);
        let renamed = blocking(move || ops::rename(&parent, &old_name, &new_name)).await?;
        write_result(results.get().init_result(), &renamed);
        Ok(())
    }

    async fn transfer(self: Rc<Self>, params: file_service::TransferParams, mut results: file_service::TransferResults) -> Result<(), capnp::Error> {
        let params = params.get()?;
        let sources = paths(params.get_sources())?;
        if let Some(relative) = sources.iter().find(|p| !p.is_absolute()) {
            return Err(capnp::Error::failed(format!("not an absolute path: {}", relative.display())));
        }
        let destination = absolute(text(params.get_destination())?)?;
        let is_move = params.get_mode()? == TransferMode::Move;
        let policy = params.get_conflicts()?;
        let cancel = Cancel::new();
        let context = self.context.clone();
        ops::run_job(params.get_listener()?, cancel.clone(), move |port| ops::transfer(port, &context, &sources, &destination, is_move, policy));
        results.get().set_job(Handle::client(cancel));
        Ok(())
    }

    async fn trash(self: Rc<Self>, params: file_service::TrashParams, mut results: file_service::TrashResults) -> Result<(), capnp::Error> {
        let params = params.get()?;
        let sources = paths(params.get_paths())?;
        let cancel = Cancel::new();
        ops::run_job(params.get_listener()?, cancel.clone(), move |port| trash::put(port, &sources));
        results.get().set_job(Handle::client(cancel));
        Ok(())
    }

    async fn watch_trash(
        self: Rc<Self>,
        params: file_service::WatchTrashParams,
        mut results: file_service::WatchTrashResults,
    ) -> Result<(), capnp::Error> {
        let cancel = Cancel::new();
        trash::watch(params.get()?.get_listener()?, self.context.clone(), cancel.clone());
        results.get().set_subscription(Handle::client(cancel));
        Ok(())
    }

    async fn restore(self: Rc<Self>, params: file_service::RestoreParams, mut results: file_service::RestoreResults) -> Result<(), capnp::Error> {
        let params = params.get()?;
        let ids: Vec<String> = params.get_ids()?.iter().map(|t| Ok(t?.to_string()?)).collect::<capnp::Result<_>>()?;
        let cancel = Cancel::new();
        ops::run_job(params.get_listener()?, cancel.clone(), move |_| trash::restore(&ids));
        results.get().set_job(Handle::client(cancel));
        Ok(())
    }

    async fn empty_trash(
        self: Rc<Self>,
        params: file_service::EmptyTrashParams,
        mut results: file_service::EmptyTrashResults,
    ) -> Result<(), capnp::Error> {
        let cancel = Cancel::new();
        ops::run_job(params.get()?.get_listener()?, cancel.clone(), move |_| trash::purge(None));
        results.get().set_job(Handle::client(cancel));
        Ok(())
    }

    async fn purge(self: Rc<Self>, params: file_service::PurgeParams, mut results: file_service::PurgeResults) -> Result<(), capnp::Error> {
        let params = params.get()?;
        let ids: Vec<String> = params.get_ids()?.iter().map(|t| Ok(t?.to_string()?)).collect::<capnp::Result<_>>()?;
        let cancel = Cancel::new();
        ops::run_job(params.get_listener()?, cancel.clone(), move |_| trash::purge(Some(&ids)));
        results.get().set_job(Handle::client(cancel));
        Ok(())
    }

    async fn watch_places(
        self: Rc<Self>,
        params: file_service::WatchPlacesParams,
        mut results: file_service::WatchPlacesResults,
    ) -> Result<(), capnp::Error> {
        let cancel = Cancel::new();
        bookmarks::watch(params.get()?.get_listener()?, self.context.clone(), cancel.clone());
        results.get().set_subscription(Handle::client(cancel));
        Ok(())
    }

    async fn add_bookmark(self: Rc<Self>, params: file_service::AddBookmarkParams, mut results: file_service::AddBookmarkResults) -> Result<(), capnp::Error> {
        let params = params.get()?;
        let (path, name, before) = (text(params.get_path())?, text(params.get_name())?, text(params.get_before())?);
        let outcome = self.change_places(move |file, special| bookmarks::add(file, special, &path, &name, &before)).await?;
        write_result(results.get().init_result(), &outcome);
        Ok(())
    }

    async fn remove_bookmark(
        self: Rc<Self>,
        params: file_service::RemoveBookmarkParams,
        mut results: file_service::RemoveBookmarkResults,
    ) -> Result<(), capnp::Error> {
        let id = text(params.get()?.get_id())?;
        let outcome = self.change_places(move |file, special| bookmarks::remove(file, special, &id)).await?;
        write_result(results.get().init_result(), &outcome);
        Ok(())
    }

    async fn rename_bookmark(
        self: Rc<Self>,
        params: file_service::RenameBookmarkParams,
        mut results: file_service::RenameBookmarkResults,
    ) -> Result<(), capnp::Error> {
        let params = params.get()?;
        let (id, name) = (text(params.get_id())?, text(params.get_name())?);
        let outcome = self.change_places(move |file, special| bookmarks::rename(file, special, &id, &name)).await?;
        write_result(results.get().init_result(), &outcome);
        Ok(())
    }

    async fn move_bookmark(self: Rc<Self>, params: file_service::MoveBookmarkParams, mut results: file_service::MoveBookmarkResults) -> Result<(), capnp::Error> {
        let params = params.get()?;
        let (id, before) = (text(params.get_id())?, text(params.get_before())?);
        let outcome = self.change_places(move |file, special| bookmarks::move_before(file, special, &id, &before)).await?;
        write_result(results.get().init_result(), &outcome);
        Ok(())
    }

    async fn set_place_hidden(
        self: Rc<Self>,
        params: file_service::SetPlaceHiddenParams,
        mut results: file_service::SetPlaceHiddenResults,
    ) -> Result<(), capnp::Error> {
        let params = params.get()?;
        let (path, hidden) = (text(params.get_path())?, params.get_hidden());
        let outcome = self.change_places(move |file, special| bookmarks::set_place_hidden(file, special, &path, hidden)).await?;
        write_result(results.get().init_result(), &outcome);
        Ok(())
    }
}

impl Service {
    /// A change of the file of places, one at a time, on a blocking thread
    async fn change_places(
        &self,
        change: impl FnOnce(&std::path::Path, &crate::entry::SpecialFolders) -> Result<(), String> + Send + 'static,
    ) -> Result<Result<(), String>, capnp::Error> {
        let context = self.context.clone();
        blocking(move || {
            let _one_at_a_time = context.places_lock.lock().unwrap_or_else(|e| e.into_inner());
            change(&bookmarks::file(), &context.special)
        })
        .await
    }
}

/// Serves one client connection in the background
pub fn serve(stream: tokio::net::UnixStream, bootstrap: capnp::capability::Client) {
    let (reader, writer) = stream.compat().split();
    let network = twoparty::VatNetwork::new(
        futures::io::BufReader::new(reader),
        futures::io::BufWriter::new(writer),
        rpc_twoparty_capnp::Side::Server,
        Default::default(),
    );
    let rpc_system = RpcSystem::new(Box::new(network), Some(bootstrap));
    tokio::task::spawn_local(async move {
        let _ = rpc_system.await;
    });
}
