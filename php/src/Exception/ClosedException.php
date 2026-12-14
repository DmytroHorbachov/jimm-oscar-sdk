<?php

declare(strict_types=1);

namespace Jimm\Oscar\Exception;

/** The client was closed; create a new one with Client::connect(). */
final class ClosedException extends OscarException
{
}
