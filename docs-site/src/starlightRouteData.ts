import { defineRouteMiddleware } from '@astrojs/starlight/route-data';

export const onRequest = defineRouteMiddleware((context) => {
	const route = context.locals.starlightRoute;
	// Fallback pages render the default locale's content, so declare that language.
	if (route.isFallback) route.lang = 'en';
});
