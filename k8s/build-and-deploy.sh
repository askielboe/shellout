#!/usr/bin/env bash
# Build the shellout-server multi-arch image, push to GHCR, apply k8s
# manifests, and roll the deployment. Run from anywhere; cd's to the repo root.
#
# Usage:
#   k8s/build-and-deploy.sh [VERSION]            # build + push + apply + rollout
#   k8s/build-and-deploy.sh --build-only [VER]   # build + push, no kubectl
#   k8s/build-and-deploy.sh --deploy-only        # apply + rollout, reuse :latest
#   k8s/build-and-deploy.sh --force [VERSION]    # allow a dirty working tree
#
# The image is tagged `:VERSION` (default = `YYYYMMDD-HHMMSS-<git-short>`) and
# also retagged `:latest`. The Deployment pins `:latest` with
# `imagePullPolicy: Always`, so the rollout-restart at the end pulls fresh.

set -euo pipefail

IMAGE_NAME="ghcr.io/askielboe/shellout-server"
NAMESPACE="shellout"
DEPLOYMENT="shellout-server"
PLATFORMS="linux/arm64,linux/amd64"

REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$REPO_ROOT"

BUILD=1
DEPLOY=1
FORCE=0
VERSION=""

for arg in "$@"; do
    case "$arg" in
        --build-only)  DEPLOY=0 ;;
        --deploy-only) BUILD=0 ;;
        --force)       FORCE=1 ;;
        -*)
            echo "unknown flag: $arg" >&2
            exit 2
            ;;
        *) VERSION="$arg" ;;
    esac
done

if [[ -z "$VERSION" ]]; then
    VERSION="$(date +%Y%m%d-%H%M%S)-$(git rev-parse --short HEAD)"
fi

if [[ "$BUILD" -eq 1 && "$FORCE" -eq 0 ]]; then
    if ! git diff --quiet HEAD --; then
        echo "error: working tree has uncommitted changes." >&2
        echo "        commit, stash, or rerun with --force." >&2
        exit 1
    fi
fi

if [[ "$BUILD" -eq 1 ]]; then
    echo "==> building $IMAGE_NAME:$VERSION (+ :latest) for $PLATFORMS"
    docker buildx build \
        --platform "$PLATFORMS" \
        --tag "$IMAGE_NAME:$VERSION" \
        --tag "$IMAGE_NAME:latest" \
        --push \
        .
fi

if [[ "$DEPLOY" -eq 1 ]]; then
    GIT_HASH="$(git rev-parse --short HEAD)"
    GIT_MSG="$(git log -1 --pretty=format:%s)"
    CHANGE_CAUSE="${GIT_HASH}: ${GIT_MSG}"

    echo "==> applying manifests in k8s/"
    # Apply everything except secret templates and any uncommitted real secrets.
    # `kubectl apply -f k8s/` walks the dir but skips files we don't want.
    kubectl apply \
        -f k8s/00-namespace.yaml \
        -f k8s/10-pvc.yaml \
        -f k8s/20-deployment.yaml \
        -f k8s/30-service.yaml \
        -f k8s/40-ingress.yaml

    echo "==> annotating change-cause: $CHANGE_CAUSE"
    kubectl -n "$NAMESPACE" annotate \
        "deployment/$DEPLOYMENT" \
        "kubernetes.io/change-cause=$CHANGE_CAUSE" \
        --overwrite >/dev/null

    echo "==> rollout-restart to pull :latest"
    kubectl -n "$NAMESPACE" rollout restart "deployment/$DEPLOYMENT"

    echo "==> waiting for rollout to complete"
    kubectl -n "$NAMESPACE" rollout status "deployment/$DEPLOYMENT" --timeout=5m
fi

echo "done."
