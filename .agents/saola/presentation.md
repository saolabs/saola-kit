# Pages and clients

Declare the context in application configuration and register named routes inside the owning module. With the page feature, associate a page route with its view using .page("<view key>") and return SaolaPage from its handler. The first navigation receives the HTML document; SPA navigation receives the Saola envelope. Keep route names, parameters, view keys and client links consistent. In an existing application that declares PAGES tables, extend its existing mechanism.

Edit view sources under resources/saola/<context>/themes/<theme>/views/. Put shared client helpers under resources/saola/_app/ and assets with the shared, context or theme code that owns them. Use the application's Saola compile and asset publishing commands. The generated client classes and SSR templates come from the same .sao source.

For a data-backed view declare @await and handle loading, empty and error states. Keep setup declarations above the template. Source user-facing text from locale catalogs. Attach auth/guest middleware to server routes and the equivalent client navigation guard. Recheck access to the specific resource at the server on every mutation.

For a desktop wrapper, reuse app pages or the api context. Previewing a draft, resizing media and selecting files fit on the device. Keep authoritative revisions, approvals, service credentials and durable jobs on the server. Validate the submitted result even when the client has already checked it.
