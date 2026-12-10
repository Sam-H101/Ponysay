# syntax=docker/dockerfile:1

# Alpine's Rust toolchain targets musl, so the binary is statically linked
# and can run in an empty image.
FROM rust:1-alpine AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY src src
RUN cargo build --release --locked

# Lay out the final filesystem: the binary finds its data in ../share/ponysay.
RUN mkdir -p /out/usr/bin /out/usr/share/ponysay \
 && cp target/release/ponysay /out/usr/bin/ponysay \
 && ln -s ponysay /out/usr/bin/ponythink
COPY balloons /out/usr/share/ponysay/balloons
COPY ponyquotes /out/usr/share/ponysay/ponyquotes
COPY ponies /out/usr/share/ponysay/ponies
COPY extraponies /out/usr/share/ponysay/extraponies
RUN /out/usr/bin/ponysay -f applejack --color never "image built"

FROM scratch
COPY --from=build /out/ /
ENV PATH=/usr/bin
ENTRYPOINT ["/usr/bin/ponysay"]
