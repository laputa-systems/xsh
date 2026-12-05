"""Environment that keeps measured XSH runs on fresh-source preparation."""

import os
from collections.abc import Mapping

ENVIRONMENT = {'XSH_PREPARED_CACHE': 'off'}
DOCKER_ARGUMENTS = [argument for name, value in ENVIRONMENT.items() for argument in ('-e', f'{name}={value}')]


def child_environment(base: Mapping[str, str] | None = None) -> dict[str, str]:
    return {**(os.environ if base is None else base), **ENVIRONMENT}
