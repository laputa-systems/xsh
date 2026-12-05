"""Environment that keeps measured XSH runs on fresh-source preparation."""

ENVIRONMENT = {'XSH_PREPARED_CACHE': 'off'}
DOCKER_ARGUMENTS = [argument for name, value in ENVIRONMENT.items() for argument in ('-e', f'{name}={value}')]
