use std::cell::RefCell;
use std::ops::Div;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use libpulse_binding::mainloop::standard::Mainloop;
use libpulse_binding::proplist::Proplist;
use libpulse_binding::context::{Context, FlagSet as ContextFlagSet};
use libpulse_binding::context::subscribe::InterestMaskSet;
use libpulse_binding::volume::Volume;

pub struct Pulse
{
    mainloop: Mainloop,
    context: Context,
    pub ready: bool,
    // Last known volume, kept up to date via server change events. The keepalive
    // loop requests the volume every second while the dial shows the volume
    // screen, so without this cache we would flood the server with a full sink
    // list introspection query every second.
    volume: Rc<RefCell<u8>>,
    // Set whenever a server event signals a change (the callback shares this).
    dirty: Rc<RefCell<bool>>,
}

impl Pulse
{
    pub fn new() -> Pulse
    {
        let mainloop = Mainloop::new().expect("Failed to create mainloop");
        let proplist = Proplist::new().unwrap();
        let mut context = Context::new_with_proplist(&mainloop, "mountain-keyboard-daemon", &proplist)
            .expect("Failed to create connection context");

        let volume: Rc<RefCell<u8>> = Rc::new(RefCell::new(0));
        // Start dirty so the first request performs a real query
        let dirty: Rc<RefCell<bool>> = Rc::new(RefCell::new(true));
        let event_dirty = Rc::clone(&dirty);

        // Mark the cache stale whenever the server reports a change. The callback
        // runs on this same mainloop thread, so RefCell is fine here.
        context.set_subscribe_callback(Some(Box::new(move |_facility, _operation, _index|
        {
            *event_dirty.borrow_mut() = true;
        })));

        context.connect(None, ContextFlagSet::NOFLAGS, None).expect("Failed to connect context");

        Pulse { mainloop: mainloop, context: context, ready: false, volume: volume, dirty: dirty }
    }

    pub fn wait_until_ready(&mut self)
    {
        loop
        {
            match self.context.get_state() {
                libpulse_binding::context::State::Ready => break,
                libpulse_binding::context::State::Failed |
                libpulse_binding::context::State::Terminated =>
                {
                    eprintln!("Context state failed/terminated, quitting...");
                    return;
                }
                _ => { self.mainloop.iterate(false); }
            }
        }
        self.ready = true;

        // Ask the server to send us change notifications (this must be done after
        // the context is ready). If it fails, the cache simply never clears and we
        // fall back to the old query-per-request behaviour.
        let op = self.context.subscribe(InterestMaskSet::SINK | InterestMaskSet::SERVER, |_| {});
        while op.get_state() == libpulse_binding::operation::State::Running
        {
            self.mainloop.iterate(false);
        }
    }

    pub fn get_volume(&mut self) -> u8
    {
        // Serve the cached value unless something has signalled a change since
        // the last query. This is what stops the per-second keepalive from
        // flooding the audio server with introspection requests.
        if !*self.dirty.borrow()
        {
            return *self.volume.borrow();
        }

        // Clear the flag before querying, so a change arriving mid-query
        // re-marks it instead of being swallowed by the fresh result
        *self.dirty.borrow_mut() = false;

        let vol = Arc::new(Mutex::new(0_u8));
        let vol_copy = Arc::clone(&vol);
        let op = self.context.introspect().get_sink_info_list(move |info|
        {
            match info
            {
                libpulse_binding::callbacks::ListResult::Item(device) =>
                {
                    if device.state == libpulse_binding::def::SinkState::Running
                    {
                        if device.mute
                        {
                            *vol_copy.lock().unwrap() = 0
                        }
                        else
                        {
                            let v = device.volume.max();
                            let v_f = v.0 as f32;
                            let normal = Volume::NORMAL.0 as f32;
                            let v = (v_f.div(normal) * 100.0).round() as u8;
                            *vol_copy.lock().unwrap() = v;
                        }
                    }
                }
                _ => {}
            }
        });
        while op.get_state() == libpulse_binding::operation::State::Running
        {
            self.mainloop.iterate(false);
        }
        let v = *vol.lock().unwrap();
        // Only cache the result if it was not invalidated by a change that
        // arrived while the query was running
        if !*self.dirty.borrow()
        {
            *self.volume.borrow_mut() = v;
        }
        v
    }
}

impl Drop for Pulse
{
    fn drop(&mut self) 
    {
        self.context.disconnect();
        self.mainloop.quit(libpulse_binding::def::Retval(0));
    }
}
