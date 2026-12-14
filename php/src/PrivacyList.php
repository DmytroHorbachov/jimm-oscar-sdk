<?php

declare(strict_types=1);

namespace Jimm\Oscar;

/** A privacy list. */
enum PrivacyList: string
{
    /** Always sees this account, even when it is invisible. */
    case Visible = 'visible';
    /** Never sees this account. */
    case Invisible = 'invisible';
    /** Messages from these users are dropped. */
    case Ignore = 'ignore';
}
