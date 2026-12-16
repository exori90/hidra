# Where the Linux programs are built. An old system on purpose: programs run on the
# glibc they were built with and newer ones. Used by tools/Publish-Linux.ps1 and by
# the checks on GitHub.
FROM ubuntu:22.04
RUN echo 'Acquire::Retries "5";' > /etc/apt/apt.conf.d/80retries && apt-get update && apt-get install -y --no-install-recommends ca-certificates curl gcc g++ make pkg-config libudev-dev \
    desktop-file-utils python3 && rm -rf /var/lib/apt/lists/*
RUN curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal -c clippy -c rust-docs
ENV PATH=/root/.cargo/bin:$PATH CARGO_TARGET_DIR=/target
WORKDIR /src
