<?php

declare(strict_types=1);

namespace Jimm\Oscar\Exception;

/** Wrong UIN or password, or the account is blocked. */
final class LoginRefusedException extends OscarException
{
}
