# Hubble HD over a slower connection

Run these examples on the host serving the pane. They assume a [local build](../README.md#running-it-by-hand) on macOS. For Windows, use the executable path on that host and add `trust=1`.

For the Rust field, start with **30 Hz and PNG8**. The viewer preferred a smoother glow on the [iPhone](rust-field.md#viewing-from-a-phone) and more detail with the standard palette on the [iPad](rust-field.md#viewing-from-an-ipad). You can [put both in the Rex menu](rust-field.md#keep-both-choices-in-rex) and keep full color on the Mac. Everyone viewing a pane sees the same setting.

```fish
# iPhone
./rust/target/release/hubble-hd scene=field fps=30 scale=0.25 format=png8 palette=gradient
# iPad
./rust/target/release/hubble-hd scene=field fps=30 scale=0.2925 format=png8 palette=standard crowd=0.5
```

On the iPad, 0.2925 looked smooth through one busy approach. In a [later comparison](tablet-resolution.md#did-a-larger-picture-cause-the-jitter), both 0.375 and 0.2925 showed frequent brief jitter. Keep 0.2925 for detail or use `scale=0.21875` on either device for a lighter load. That size [stayed smooth for over four minutes on the iPad](tablet-focus.md#the-ipad-run), with softer small stars.

PNG8 trades some color precision and host CPU for lower traffic. Omit both `format` and `palette` for full color. The [shared PNG8 experiment](rex-shared-png8.md) reduced local CPU. The [iPad results](rex-shared-png8.md#what-the-ipad-viewer-saw) varied with run order.

The Rust field can [fade distant galaxies before lowering the frame rate](field-pressure.md). Add `adaptive=crowd --stats` to try it. This responds to sustained trouble drawing or sending frames, or to an explicit upload budget. A slow viewer can still fall behind without a signal reaching Hubble. Adaptation is off by default.

On the iPad, [preloaded clips](tablet-motion.md) looked smooth at both 30 and 60 Hz. For live viewing, keep 30 Hz while checking [how Rex connects over Tailscale or SSH](rex-traffic.md#does-ssh-change-the-path).
