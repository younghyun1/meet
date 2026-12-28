function meet-install --description 'Build meet from its checkout and install it with its fish functions'
    # This file is linked from the checkout, so its real path leads back there.
    set -l repo (path resolve (path dirname (path resolve (status filename)))/../..)

    # Cargo reads the toolchain and build flags from the directory it runs in.
    pushd $repo
    cargo build --release --locked
    set -l result $status
    popd
    test $result -eq 0; or return $result

    mkdir -p ~/.local/bin $__fish_config_dir/functions
    install -m 755 $repo/target/aarch64-apple-darwin/release/meet ~/.local/bin/meet
    or return
    ln -sf $repo/fish/functions/*.fish $__fish_config_dir/functions/
    fish_add_path ~/.local/bin
    ~/.local/bin/meet setup
end
