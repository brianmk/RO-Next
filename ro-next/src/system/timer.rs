use std::time::Instant;

use ragnarok_packets::ClientTick;

pub struct FrameTimers {
    pub delta_time: f64,
    pub client_tick: ClientTick,
    pub animation_timer_ms: f32,
}

pub struct GameTimer {
    global_timer: Instant,
    previous_elapsed: f64,
    accumulate_second: f64,
    frame_counter: usize,
    frames_per_second: usize,
    animation_timer_ms: f32,
    last_packet_receive_time: Instant,
    first_tick_received: bool,
    base_client_tick: f64,
    frequency: f64,
}

impl GameTimer {
    pub fn new() -> Self {
        Self {
            global_timer: Instant::now(),
            previous_elapsed: Default::default(),
            accumulate_second: Default::default(),
            frame_counter: Default::default(),
            frames_per_second: Default::default(),
            animation_timer_ms: Default::default(),
            last_packet_receive_time: Instant::now(),
            first_tick_received: false,
            base_client_tick: 0.0,
            frequency: 0.0,
        }
    }

    /// The networking system sends a request for the newest global tick rate
    /// every 10 seconds and returns an update event that contains the estimated
    /// server tick rate. We only need to gently adjust our frequency, so that
    /// no discontinuation of the local client tick occur.
    pub fn set_client_tick(&mut self, client_tick: ClientTick, packet_receive_time: Instant) {
        if !self.first_tick_received {
            // We currently trust the first client tick too much. If, because of an
            // asymmetry of the round trip time, the client tick deviates too much from the
            // real server tick, then the client needs to catch-up the real value. Since we
            // limit the client tick change to +/- 5 milliseconds each 10 seconds, such a
            // catch-up could take quite some time. Such cases are rare though, so I'm not
            // yet sure how to best counter such cases.
            self.first_tick_received = true;
            self.base_client_tick = client_tick.0 as f64;
            self.last_packet_receive_time = packet_receive_time;
            return;
        }

        let local_tick = self.get_client_tick_at(packet_receive_time);
        let tick_difference = client_tick.0 as f64 - local_tick;

        // A tick error beyond half a second is not RTT asymmetry, it is a
        // different server clock (restart, huge load spike, first reliable
        // sample after WoE congestion). Smoothing that at 5 ms per 10 s would
        // take minutes; snap instead so cast bars/cooldowns immediately agree
        // with the server.
        if tick_difference.abs() > 500.0 {
            crate::logging::log_warn!(
                "client tick: snapping to server clock (local {} ms, server {} ms, difference {:+.0} ms)",
                local_tick,
                client_tick.0,
                tick_difference
            );
            self.base_client_tick = client_tick.0 as f64;
            self.frequency = 0.0;
            self.last_packet_receive_time = packet_receive_time;
            return;
        }

        // Otherwise make the difference up over the next resync interval
        // (2 s), clamped so one noisy RTT sample cannot warp animations. The
        // frequency is a multiplier of real time: `frequency * elapsed * 1000`
        // milliseconds are added on top of the normal clock.
        self.frequency = (tick_difference / 2000.0).clamp(-0.10, 0.10);

        self.base_client_tick = local_tick;
        self.last_packet_receive_time = packet_receive_time;
    }

    #[cfg_attr(feature = "debug", ro_next_debug::profile)]
    pub fn get_client_tick_at(&self, time: Instant) -> f64 {
        let elapsed = time.duration_since(self.last_packet_receive_time).as_secs_f64();
        self.base_client_tick + (elapsed * 1000.0) + (elapsed * self.frequency * 1000.0)
    }

    #[cfg_attr(feature = "debug", ro_next_debug::profile("update game timers"))]
    pub fn update(&mut self) -> FrameTimers {
        let new_elapsed = self.global_timer.elapsed().as_secs_f64();
        let delta_time = new_elapsed - self.previous_elapsed;

        self.frame_counter += 1;
        self.accumulate_second += delta_time;
        self.animation_timer_ms += 1000.0 * delta_time as f32;
        self.previous_elapsed = new_elapsed;

        if self.accumulate_second > 1.0 {
            self.frames_per_second = self.frame_counter;
            self.accumulate_second -= 1.0;
            self.frame_counter = 0;
        }

        let tick = self.get_client_tick_at(Instant::now());
        let client_tick = ClientTick(tick.round() as u32);

        let animation_timer_ms = self.animation_timer_ms;

        FrameTimers {
            delta_time,
            client_tick,
            animation_timer_ms,
        }
    }

    #[cfg(feature = "debug")]
    pub fn last_frames_per_second(&self) -> usize {
        self.frames_per_second
    }
}

#[cfg(test)]
mod increment {
    use crate::system::GameTimer;

    #[test]
    fn update_increments_frame_counter() {
        let mut game_timer = GameTimer::new();
        game_timer.update();
        assert_eq!(game_timer.frame_counter, 1);
    }

    #[test]
    fn large_tick_error_snaps_instead_of_drifting_for_minutes() {
        use std::time::Instant;

        use ragnarok_packets::ClientTick;

        let mut game_timer = GameTimer::new();
        let now = Instant::now();
        game_timer.set_client_tick(ClientTick(10_000), now);
        // The server is 2 s ahead of the local estimate: snap to it.
        game_timer.set_client_tick(ClientTick(12_000), now);

        let tick = game_timer.get_client_tick_at(now);
        assert!((tick - 12_000.0).abs() < 1.0, "tick was {tick}");
    }

    #[test]
    fn small_tick_error_is_smoothed_not_snapped() {
        use std::time::Instant;

        use ragnarok_packets::ClientTick;

        let mut game_timer = GameTimer::new();
        let now = Instant::now();
        game_timer.set_client_tick(ClientTick(10_000), now);
        game_timer.set_client_tick(ClientTick(10_050), now);

        // 50 ms must not jump the clock immediately; it is made up over time.
        let tick = game_timer.get_client_tick_at(now);
        assert!((tick - 10_000.0).abs() < 1.0, "tick was {tick}");
        let later = game_timer.get_client_tick_at(now + std::time::Duration::from_secs(1));
        assert!(later > 10_900.0 && later < 11_100.0, "tick was {later}");
    }

    #[test]
    fn update_increments_timers() {
        let mut game_timer = GameTimer::new();

        let animation_timer_ms = game_timer.animation_timer_ms;

        std::thread::sleep(std::time::Duration::from_millis(10));
        game_timer.update();

        let updated_animation_timer_ms = game_timer.animation_timer_ms;

        assert!(updated_animation_timer_ms > animation_timer_ms);
    }
}
