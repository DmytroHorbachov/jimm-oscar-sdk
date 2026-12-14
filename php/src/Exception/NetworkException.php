<?php

declare(strict_types=1);

namespace Jimm\Oscar\Exception;

/** Network failure or the server is unreachable. Safe to retry later. */
final class NetworkException extends OscarException
{
}
