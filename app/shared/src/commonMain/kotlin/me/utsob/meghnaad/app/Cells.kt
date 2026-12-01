package me.utsob.meghnaad.app

/**
 * What a cell needs to know of the settings, for the report [name]: the taskrc and the report, from which the engine makes
 * the rest (its dates, its own `dateformat` first, indicators, journal and colours: `tc_core::cells::Ctx::of`), this app's
 * appearance, and the phone's zone. `udas` is for the group headers' labels.
 */
fun Store.cellCtx(name: String): Ctx = Ctx(
    now = now,
    tz = utcOffset,
    offsetAt = ::offsetAt,
    udas = config?.config?.udas ?: emptyMap(),
    transformations = rules,
    idFallback = appearance.idFallback,
    config = config?.config,
    report = name,
)
