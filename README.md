# Twistforge

**Forge any twisty puzzle, then scramble it, solve it, turn it.**

A workshop for Rubik's-Cube-style permutation puzzles, built on one general puzzle model instead
of a list of special cases:

- **Play** cubes from 2×2×2 to 10×10×10, n×m×k cuboids, Pyraminx and Megaminx in several sizes,
  and bandaged cubes, in a realistic 3D view.
- **Solve** any of them efficiently, and the small ones (2×2×2, 3×3×3, Pyraminx) optimally.
- **Scan** a physical puzzle with the device camera and have it solved.
- **Build** new variants in a studio: reshape the outer surface, project images onto it, and,
  optionally, design new mechanisms and export printable pieces.

**Status:** milestone M0 (the skeleton) is built: the three toolchains, both engine bridges, Docker
Compose and CI, with no puzzle code yet. Read [docs/design.md](docs/design.md) for the design and
the milestones, and [docs/decisions.md](docs/decisions.md) for what has been decided and why.

## Run it

The whole stack in Docker (host, solver service, PostgreSQL):

```bash
cp .env.example .env
```

Set `POSTGRES_PASSWORD` in `.env`, then:

```bash
docker compose up -d --build
```

```bash
tools/smoke/compose-smoke.sh
```

The app is at http://localhost:8080. For development without Docker, see the READMEs of
[engine/](engine/README.md), [server/](server/README.md) and [ui/](ui/README.md).
